//! Region probes: the round trip to each region's relay, as the latency list a matchmaking
//! ticket carries, and the choice of the lowest-latency acceptable region.
use crate::{OnlineError, protocol::MAX_IDENT_BYTES, text::valid_ident};
use engine_net_nat::{ControlAgent, ReflexiveClient, ReflexiveConfig, ReflexiveOutcome};
use std::{
    collections::BTreeMap,
    net::{Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket},
    time::Instant,
};

/// Most regions one probe covers.
pub const MAX_REGIONS: usize = 8;

/// A region and the relay (which also answers probes) serving it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region {
    /// Region name used in tickets.
    pub name: String,
    /// Address of the region's relay.
    pub relay: SocketAddr,
}

struct Probe {
    name: String,
    agent: ReflexiveClient,
    sent: Option<Instant>,
}
impl Probe {
    fn due(&mut self, now: Instant) -> Option<engine_net_nat::Transmit> {
        let packet = self.agent.poll_transmit(now)?;
        // Retries share the transaction ID. A reply can still be for the first datagram.
        self.sent.get_or_insert(now);
        Some(packet)
    }

    fn latency(&self, now: Instant) -> Option<u16> {
        let elapsed = now.saturating_duration_since(self.sent?).as_millis();
        Some(u16::try_from(elapsed).unwrap_or(u16::MAX))
    }
}

/// Probes running over one nonblocking UDP socket.
pub struct RegionProbe {
    socket: UdpSocket,
    pending: Vec<Probe>,
    latencies: BTreeMap<String, u16>,
}
impl RegionProbe {
    /// Starts probing `regions`, which must share one address family.
    ///
    /// # Errors
    ///
    /// [`OnlineError::Invalid`] for no region, more than [`MAX_REGIONS`], duplicate or invalid
    /// names, mixed address families or an unusable relay address.
    /// [`OnlineError::Io`] if the socket cannot be set up.
    pub fn new(regions: &[Region]) -> Result<Self, OnlineError> {
        let first = regions.first().ok_or(OnlineError::Invalid("no region"))?;
        if regions.len() > MAX_REGIONS {
            return Err(OnlineError::Invalid("too many regions"));
        }
        let now = Instant::now();
        let mut names = std::collections::BTreeSet::new();
        let pending = regions
            .iter()
            .map(|region| {
                if !valid_ident(&region.name, MAX_IDENT_BYTES) || !names.insert(&region.name) {
                    return Err(OnlineError::Invalid("invalid or duplicate region name"));
                }
                if region.relay.is_ipv4() != first.relay.is_ipv4() {
                    return Err(OnlineError::Invalid("mixed relay address families"));
                }
                Ok(Probe {
                    name: region.name.clone(),
                    agent: ReflexiveClient::new(now, region.relay, ReflexiveConfig::default())
                        .map_err(|_| OnlineError::Invalid("region relay address"))?,
                    sent: None,
                })
            })
            .collect::<Result<_, OnlineError>>()?;
        Ok(Self {
            socket: udp_for(first.relay)?,
            pending,
            latencies: BTreeMap::new(),
        })
    }
    /// One nonblocking pass; true once every region answered or gave up.
    pub fn poll(&mut self) -> bool {
        // Process queued replies before the retry timer can declare a transaction timed out.
        let mut buffer = [0; 2048];
        for _ in 0..64 {
            match self.socket.recv_from(&mut buffer) {
                Ok((len, from)) => {
                    let now = Instant::now();
                    for probe in &mut self.pending {
                        if probe.agent.handle(now, from, &buffer[..len]) {
                            break;
                        }
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                // Windows reports a closed port as a receive error; the probe times out.
                Err(_) => {}
            }
        }
        let now = Instant::now();
        for probe in &mut self.pending {
            while let Some(transmit) = probe.due(now) {
                // A failed send is packet loss.
                let _ = self.socket.send_to(&transmit.payload, transmit.destination);
            }
        }
        let latencies = &mut self.latencies;
        self.pending.retain(|probe| match probe.agent.outcome() {
            ReflexiveOutcome::Pending => true,
            ReflexiveOutcome::Discovered(_) => {
                if let Some(ms) = probe.latency(now) {
                    latencies.insert(probe.name.clone(), ms);
                }
                false
            }
            _ => false,
        });
        self.pending.is_empty()
    }
    /// Milliseconds per region that answered: the `latencies` of a ticket.
    pub fn latencies(&self) -> &BTreeMap<String, u16> {
        &self.latencies
    }
}

pub(super) fn udp_for(remote: SocketAddr) -> Result<UdpSocket, OnlineError> {
    let bind: SocketAddr = match remote {
        SocketAddr::V4(a) if a.ip().is_loopback() => (Ipv4Addr::LOCALHOST, 0).into(),
        SocketAddr::V4(_) => (Ipv4Addr::UNSPECIFIED, 0).into(),
        SocketAddr::V6(a) if a.ip().is_loopback() => (Ipv6Addr::LOCALHOST, 0).into(),
        SocketAddr::V6(_) => (Ipv6Addr::UNSPECIFIED, 0).into(),
    };
    let socket = UdpSocket::bind(bind)?;
    socket.set_nonblocking(true)?;
    Ok(socket)
}

/// The listed region with the lowest measured latency of at most `max_ms`; ties go to the
/// smallest name, as match placement does.
pub fn select_region<'a>(
    regions: &'a [Region],
    latencies: &BTreeMap<String, u16>,
    max_ms: u16,
) -> Option<&'a Region> {
    regions
        .iter()
        .filter_map(|r| latencies.get(&r.name).map(|&ms| (ms, r)))
        .filter(|&(ms, _)| ms <= max_ms)
        .min_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)))
        .map(|(_, r)| r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        limits::OnlineLimits,
        matchmaking::{Matchmaker, ModeRules},
        protocol::TicketSpec,
    };
    use engine_net_nat::{RelayLimits, RelayServer, RelayService};
    use std::time::Duration;

    #[test]
    fn a_retry_cannot_make_a_late_reply_the_fastest_region() {
        let start = Instant::now();
        let far = Region {
            name: "far".into(),
            relay: "127.0.0.1:4001".parse().unwrap(),
        };
        let near = Region {
            name: "near".into(),
            relay: "127.0.0.1:4002".parse().unwrap(),
        };
        let mut probe = Probe {
            name: far.name.clone(),
            agent: ReflexiveClient::new(start, far.relay, ReflexiveConfig::default()).unwrap(),
            sent: None,
        };
        assert!(probe.due(start).is_some());
        assert!(probe.due(start + Duration::from_millis(200)).is_some());
        let ms = probe.latency(start + Duration::from_millis(220)).unwrap();
        assert_eq!(ms, 220);
        let latencies = BTreeMap::from([(far.name.clone(), ms), (near.name.clone(), 80)]);
        let regions = [far, near];
        assert_eq!(select_region(&regions, &latencies, 100), Some(&regions[1]));
        assert_eq!(select_region(&regions[..1], &latencies, 100), None);
    }

    #[test]
    fn region_names_and_address_families_are_checked_before_socket_setup() {
        let first = Region {
            name: "a".into(),
            relay: "127.0.0.1:4001".parse().unwrap(),
        };
        for (name, address) in [
            ("a", "127.0.0.1:4002"),
            ("b", "[::1]:4002"),
            ("bad name", "127.0.0.1:4002"),
        ] {
            let second = Region {
                name: name.into(),
                relay: address.parse().unwrap(),
            };
            assert!(matches!(
                RegionProbe::new(&[first.clone(), second]),
                Err(OnlineError::Invalid(_))
            ));
        }
    }

    fn relay() -> RelayService<UdpSocket> {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_nonblocking(true).unwrap();
        let server = RelayServer::new(Instant::now(), RelayLimits::default(), |_, _| None).unwrap();
        RelayService::new(socket, server)
    }

    #[test]
    fn probed_latencies_place_the_match_and_pick_the_relay_in_the_fastest_region() {
        // "ap" sorts first, so choosing by name alone would be wrong.
        let (mut far, mut near) = (relay(), relay());
        let regions = [
            Region {
                name: "ap".into(),
                relay: far.local_addr().unwrap(),
            },
            Region {
                name: "eu".into(),
                relay: near.local_addr().unwrap(),
            },
        ];
        let mut probe = RegionProbe::new(&regions).unwrap();
        let start = Instant::now();
        while !probe.poll() {
            near.poll(64).unwrap();
            // The far region answers late.
            if start.elapsed() >= Duration::from_millis(60) {
                far.poll(64).unwrap();
            }
            assert!(start.elapsed() < Duration::from_secs(8), "probe timed out");
            std::thread::sleep(Duration::from_millis(1));
        }
        let latencies = probe.latencies().clone();
        assert!(latencies["ap"] > latencies["eu"], "{latencies:?}");

        let rules = ModeRules {
            max_latency_ms: u16::MAX,
            ..ModeRules::default()
        };
        let mut queue = Matchmaker::new(OnlineLimits::default(), vec![rules]).unwrap();
        for (peer, name) in [(1, "a"), (2, "b")] {
            let spec = TicketSpec {
                mode: "duel".into(),
                region: "ap".into(),
                rating: 100,
                party_size: 1,
                attributes: BTreeMap::new(),
                latencies: latencies.clone(),
                candidates: None,
            };
            queue.enqueue(peer, name, &spec, None, 0).unwrap();
        }
        let placed = queue.tick(0).matches.remove(0).region;
        assert_eq!(placed, "eu");
        let chosen = select_region(&regions, &latencies, u16::MAX).unwrap();
        assert_eq!(chosen.name, placed);
    }
}
