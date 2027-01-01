//! LAN discovery over UDP, for hosts that opt in (`OnlineLimits::lan_advertising`).
//!
//! A probe is exactly [`REQUEST_BYTES`] long and every reply is shorter, so the responder cannot
//! amplify traffic. It answers only private, link-local or loopback sources inside the configured
//! subnet, sends with a TTL of 1 so a reply cannot cross a router, limits replies per source and
//! drops anything that is not a well-formed probe without an answer. Replies are unauthenticated:
//! treat a discovered host as a hint and verify it when connecting.
//!
//! ```text
//! probe  "FWLQ" u8 version | [8] nonce | zero padding to 256 bytes
//! reply  "FWLR" u8 version | [8] nonce | u16 port | u16 players | u16 capacity |
//!        u8 len name | u8 len mode
//! ```
use crate::{
    OnlineError,
    limiter::TokenBucket,
    limits::OnlineLimits,
    text::{valid_ident, valid_text},
};
use ring::rand::{SecureRandom, SystemRandom};
use std::{
    collections::BTreeMap,
    io,
    net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket},
};

/// Length of a probe.
pub const REQUEST_BYTES: usize = 256;
const PROBE_MAGIC: &[u8; 5] = b"FWLQ\x01";
const REPLY_MAGIC: &[u8; 5] = b"FWLR\x01";
const MAX_NAME: usize = 64;
const MAX_MODE: usize = 32;
const MAX_SOURCES: usize = 1024;
const READS_PER_POLL: usize = 64;

/// An IPv4 network.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Subnet {
    /// An address of the network.
    pub addr: Ipv4Addr,
    /// Prefix length, `0..=32`.
    pub prefix: u8,
}
impl Subnet {
    /// Whether `ip` is in the network.
    pub fn contains(&self, ip: Ipv4Addr) -> bool {
        let shift = 32 - u32::from(self.prefix.min(32));
        let mask = u32::MAX.checked_shl(shift).unwrap_or(0);
        ip.to_bits() & mask == self.addr.to_bits() & mask
    }
    /// The `/24` around the address this machine would use for outside traffic (nothing is
    /// sent). Pass an explicit subnet where the network's prefix differs.
    ///
    /// # Errors
    ///
    /// The I/O error, for example without any network.
    pub fn of_local_interface() -> io::Result<Self> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9))?;
        match socket.local_addr()?.ip() {
            IpAddr::V4(addr) => Ok(Self { addr, prefix: 24 }),
            IpAddr::V6(_) => Err(io::ErrorKind::Unsupported.into()),
        }
    }
}

/// What a host advertises.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanAdvert {
    /// Display name, at most 64 bytes.
    pub name: String,
    /// Game mode, at most 32 bytes.
    pub mode: String,
    /// Port of the game server.
    pub port: u16,
    /// Players in the game.
    pub players: u16,
    /// Most players.
    pub capacity: u16,
}
impl LanAdvert {
    fn valid(&self) -> bool {
        valid_text(&self.name, MAX_NAME) && valid_ident(&self.mode, MAX_MODE)
    }
}

/// Nonsecret counters of a [`LanResponder`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LanStats {
    /// Replies built.
    pub replies: u64,
    /// Datagrams that were not a probe.
    pub malformed: u64,
    /// Probes from outside the local subnet.
    pub outside: u64,
    /// Probes over the per-source limit.
    pub rate_limited: u64,
}

/// The advertising side.
pub struct LanResponder {
    socket: UdpSocket,
    subnet: Subnet,
    advert: LanAdvert,
    sources: BTreeMap<Ipv4Addr, TokenBucket>,
    per_second: u32,
    burst: u32,
    stats: LanStats,
}
impl LanResponder {
    /// Binds `bind` and advertises to `subnet`; `None` unless `limits.lan_advertising` is set.
    ///
    /// # Errors
    ///
    /// [`OnlineError::Invalid`] for an unusable advert; [`OnlineError::Io`] if the socket cannot
    /// be set up.
    pub fn open(
        bind: SocketAddr,
        subnet: Subnet,
        advert: LanAdvert,
        limits: &OnlineLimits,
    ) -> Result<Option<Self>, OnlineError> {
        if !limits.lan_advertising {
            return Ok(None);
        }
        if !advert.valid() {
            return Err(OnlineError::Invalid("advert"));
        }
        let socket = UdpSocket::bind(bind)?;
        socket.set_nonblocking(true)?;
        socket.set_ttl(1)?;
        Ok(Some(Self {
            socket,
            subnet,
            advert,
            sources: BTreeMap::new(),
            per_second: limits.lan_replies_per_second,
            burst: limits.lan_reply_burst,
            stats: LanStats::default(),
        }))
    }
    /// The bound address.
    ///
    /// # Errors
    ///
    /// The I/O error.
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.socket.local_addr()
    }
    /// Replaces the advert; an unusable one is ignored.
    pub fn set_advert(&mut self, advert: LanAdvert) {
        if advert.valid() {
            self.advert = advert;
        }
    }
    /// The counters.
    pub fn stats(&self) -> LanStats {
        self.stats
    }
    /// The reply to one datagram, or `None` to stay silent.
    pub fn answer(&mut self, probe: &[u8], from: SocketAddr, now_ms: u64) -> Option<Vec<u8>> {
        if probe.len() != REQUEST_BYTES
            || !probe.starts_with(PROBE_MAGIC)
            || probe[13..].iter().any(|&b| b != 0)
        {
            self.stats.malformed += 1;
            return None;
        }
        let IpAddr::V4(ip) = from.ip() else {
            self.stats.outside += 1;
            return None;
        };
        let local = ip.is_private() || ip.is_link_local() || ip.is_loopback();
        if !local || !self.subnet.contains(ip) {
            self.stats.outside += 1;
            return None;
        }
        if !self.sources.contains_key(&ip) && self.sources.len() >= MAX_SOURCES {
            // Make room by dropping sources whose allowance has refilled; forgetting those
            // gives nobody a larger allowance. A table full of active sources still refuses.
            self.sources.retain(|_, bucket| !bucket.is_full(now_ms));
            if self.sources.len() >= MAX_SOURCES {
                self.stats.rate_limited += 1;
                return None;
            }
        }
        let (per_second, burst) = (self.per_second, self.burst);
        if !self
            .sources
            .entry(ip)
            .or_insert_with(|| TokenBucket::new(per_second, burst, now_ms))
            .allow(now_ms)
        {
            self.stats.rate_limited += 1;
            return None;
        }
        let a = &self.advert;
        let mut reply = Vec::with_capacity(REQUEST_BYTES);
        reply.extend_from_slice(REPLY_MAGIC);
        reply.extend_from_slice(&probe[5..13]);
        for number in [a.port, a.players, a.capacity] {
            reply.extend_from_slice(&number.to_be_bytes());
        }
        for text in [&a.name, &a.mode] {
            reply.push(text.len() as u8);
            reply.extend_from_slice(text.as_bytes());
        }
        self.stats.replies += 1;
        Some(reply)
    }
    /// Answers the probes waiting on the socket. `now_ms` is monotonic.
    pub fn poll(&mut self, now_ms: u64) {
        // One byte more than a probe, so a longer datagram is not mistaken for one.
        let mut buffer = [0; REQUEST_BYTES + 1];
        for _ in 0..READS_PER_POLL {
            match self.socket.recv_from(&mut buffer) {
                Ok((len, from)) => {
                    if let Some(reply) = self.answer(&buffer[..len], from, now_ms) {
                        // A failed send is packet loss.
                        let _ = self.socket.send_to(&reply, from);
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                // Oversized datagrams and port-unreachable notices surface as errors.
                Err(_) => {}
            }
        }
    }
}

/// A host found on the LAN.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanHost {
    /// Where the game server listens.
    pub addr: SocketAddr,
    /// Its advert.
    pub advert: LanAdvert,
}

/// The searching side.
pub struct LanScanner {
    socket: UdpSocket,
    nonce: [u8; 8],
}
impl LanScanner {
    /// A scanner bound to `bind` (usually the unspecified address, port 0).
    ///
    /// # Errors
    ///
    /// [`OnlineError::Io`] if the socket cannot be set up.
    pub fn new(bind: SocketAddr) -> Result<Self, OnlineError> {
        let socket = UdpSocket::bind(bind)?;
        socket.set_nonblocking(true)?;
        socket.set_broadcast(true)?;
        let mut nonce = [0; 8];
        SystemRandom::new()
            .fill(&mut nonce)
            .map_err(|_| OnlineError::Invalid("no randomness"))?;
        Ok(Self { socket, nonce })
    }
    /// Sends one probe, usually to the broadcast address and the game's discovery port.
    ///
    /// # Errors
    ///
    /// The I/O error.
    pub fn probe(&self, target: SocketAddr) -> io::Result<()> {
        let mut probe = [0; REQUEST_BYTES];
        probe[..5].copy_from_slice(PROBE_MAGIC);
        probe[5..13].copy_from_slice(&self.nonce);
        self.socket.send_to(&probe, target).map(|_| ())
    }
    /// The hosts whose replies arrived since the last call.
    pub fn poll(&self) -> Vec<LanHost> {
        let mut found = Vec::new();
        let mut buffer = [0; REQUEST_BYTES];
        for _ in 0..READS_PER_POLL {
            match self.socket.recv_from(&mut buffer) {
                Ok((len, from)) => found.extend(parse_reply(&buffer[..len], &self.nonce, from)),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => {}
            }
        }
        found
    }
}

fn parse_reply(reply: &[u8], nonce: &[u8; 8], from: SocketAddr) -> Option<LanHost> {
    let rest = reply.strip_prefix(REPLY_MAGIC)?.strip_prefix(nonce)?;
    let (numbers, rest) = rest.split_at_checked(6)?;
    let number = |i: usize| u16::from_be_bytes([numbers[i], numbers[i + 1]]);
    let text = |bytes: &[u8]| {
        let (&len, bytes) = bytes.split_first()?;
        let (text, rest) = bytes.split_at_checked(usize::from(len))?;
        Some((std::str::from_utf8(text).ok()?.to_owned(), rest.to_vec()))
    };
    let (name, rest) = text(rest)?;
    let (mode, rest) = text(&rest)?;
    let advert = LanAdvert {
        name,
        mode,
        port: number(0),
        players: number(2),
        capacity: number(4),
    };
    (rest.is_empty() && advert.valid()).then(|| LanHost {
        addr: SocketAddr::new(from.ip(), advert.port),
        advert,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn advert() -> LanAdvert {
        LanAdvert {
            name: "Alice's game".into(),
            mode: "duel".into(),
            port: 4000,
            players: 1,
            capacity: 4,
        }
    }
    fn responder() -> LanResponder {
        let limits = OnlineLimits {
            lan_advertising: true,
            ..OnlineLimits::default()
        };
        let subnet = Subnet {
            addr: Ipv4Addr::LOCALHOST,
            prefix: 8,
        };
        let bind = SocketAddr::from((Ipv4Addr::LOCALHOST, 0));
        LanResponder::open(bind, subnet, advert(), &limits)
            .unwrap()
            .unwrap()
    }
    fn probe() -> Vec<u8> {
        let mut probe = vec![0; REQUEST_BYTES];
        probe[..5].copy_from_slice(PROBE_MAGIC);
        probe[5..13].copy_from_slice(&[7; 8]);
        probe
    }
    fn from(ip: [u8; 4]) -> SocketAddr {
        SocketAddr::from((ip, 50_000))
    }

    #[test]
    fn discovery_finds_an_opted_in_host_and_a_default_host_stays_silent() {
        let bind = SocketAddr::from((Ipv4Addr::LOCALHOST, 0));
        let off = LanResponder::open(
            bind,
            Subnet {
                addr: Ipv4Addr::LOCALHOST,
                prefix: 8,
            },
            advert(),
            &OnlineLimits::default(),
        );
        assert!(off.unwrap().is_none());
        let mut host = responder();
        let scanner = LanScanner::new(bind).unwrap();
        scanner.probe(host.local_addr().unwrap()).unwrap();
        let start = Instant::now();
        let found = loop {
            host.poll(0);
            let found = scanner.poll();
            if !found.is_empty() {
                break found;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "no reply");
            std::thread::yield_now();
        };
        assert_eq!(found[0].advert, advert());
        assert_eq!(found[0].addr, SocketAddr::from((Ipv4Addr::LOCALHOST, 4000)));
    }

    #[test]
    fn replies_are_smaller_than_probes_rate_limited_local_and_only_for_valid_probes() {
        let mut host = responder();
        host.set_advert(LanAdvert {
            name: "n".repeat(MAX_NAME),
            mode: "m".repeat(MAX_MODE),
            ..advert()
        });
        let local = from([127, 0, 0, 2]);
        for _ in 0..4 {
            let reply = host.answer(&probe(), local, 0).unwrap();
            assert!(reply.len() <= probe().len(), "{}", reply.len());
        }
        assert!(host.answer(&probe(), local, 0).is_none());
        assert_eq!(host.stats().rate_limited, 1);
        // Another source has its own allowance.
        assert!(host.answer(&probe(), from([127, 0, 0, 3]), 0).is_some());
        // Private but outside the subnet, and public.
        assert!(host.answer(&probe(), from([192, 168, 1, 2]), 0).is_none());
        assert!(host.answer(&probe(), from([8, 8, 8, 8]), 0).is_none());
        assert_eq!(host.stats().outside, 2);
        let mut padded = probe();
        padded[200] = 1;
        let mut long = probe();
        long.push(0);
        let mut magic = probe();
        magic[0] = b'X';
        for bad in [&probe()[..13], &padded, &long, &magic, &[]] {
            assert!(host.answer(bad, from([127, 0, 0, 4]), 0).is_none());
        }
        assert_eq!(host.stats().malformed, 5);
    }

    #[test]
    fn a_full_source_table_makes_room_once_older_sources_are_idle() {
        let mut host = responder();
        for i in 0..MAX_SOURCES {
            let ip = [127, 0, (i / 256) as u8, (i % 256) as u8];
            assert!(host.answer(&probe(), from(ip), 0).is_some(), "{i}");
        }
        let new = from([127, 1, 0, 0]);
        // While every tracked source is still active the table stays bounded.
        assert!(host.answer(&probe(), new, 0).is_none());
        assert_eq!(host.stats().rate_limited, 1);
        assert!(host.answer(&probe(), new, 60_000).is_some());
    }
}
