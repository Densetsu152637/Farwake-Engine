//! One-call client flows: a join code into a connected relayed QUIC session, and quick join.
//!
//! The calls block until done or until their timeout. Each pass calls `idle`, which an
//! application can use to sleep, or to pump other endpoints of the same thread.
use super::{
    quickjoin::{QuickJoin, QuickJoinStep, REMOVED_MESSAGE},
    regions::{Region, udp_for},
};
use crate::{
    OnlineError,
    client::{ClientEvent, OnlineClient},
    protocol::{
        Blob, ClientBody, ErrorCode, JoinTarget, ServerBody, SessionFilter, SessionId, SessionView,
        TokenKind,
    },
};
use engine_net_nat::{
    AllocationId, AllocationStatus, RelayFailure, RelaySocket, RelaySocketConfig,
};
use engine_net_quic::{QuicClient, QuicClientConfig, QuicClientSecurity};
use engine_network::{LinkEvent, MessageEndpoint, PollBudget};
use std::{
    collections::BTreeMap,
    fmt,
    net::{SocketAddr, UdpSocket},
    time::{Duration, Instant},
};

/// Session attribute naming the region whose relay the session uses.
pub const REGION_ATTRIBUTE: &str = "region";

/// Why a one-call flow failed.
#[derive(Debug)]
#[non_exhaustive]
pub enum ConnectError {
    /// The server refused: an unknown code is `NotFound`, an expired one `Expired`, too many
    /// guesses `RateLimited`.
    Refused {
        /// Machine-readable reason.
        code: ErrorCode,
        /// Human-readable reason.
        message: String,
    },
    /// The online or game connection ended.
    Disconnected(String),
    /// The deadline passed.
    Timeout,
    /// The session has no player host to connect to.
    NoHost,
    /// No relay serves the session's region, or several are configured and the session names
    /// none.
    NoRelay,
    /// The caller gave no TLS configuration for this host.
    NoSecurity,
    /// The relay refused the allocation.
    Relay(RelayFailure),
    /// A transport or setup failure.
    Failed(OnlineError),
    /// Either [`join_by_code`] or [`quick_join`] failed and its cancellation could not be queued.
    /// Poll the client to drain outstanding events. Retry [`ClientBody::CancelJoin`] with the
    /// original request ID on this connection before joining again, or disconnect to release
    /// all its memberships. A delayed `Joined` response may still arrive for this ID.
    CleanupRequired {
        /// The original JoinSession request.
        request_id: u32,
        /// The affected session, if its reply arrived.
        session_id: Option<SessionId>,
        /// Original failure.
        cause: Box<ConnectError>,
        /// Failure queuing the cancellation.
        cleanup: OnlineError,
    },
}
impl fmt::Display for ConnectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused { code, message } => write!(f, "refused ({code:?}): {message}"),
            Self::Disconnected(why) => write!(f, "disconnected: {why}"),
            Self::Timeout => f.write_str("timed out"),
            Self::NoHost => f.write_str("the session has no host"),
            Self::NoRelay => f.write_str("no relay for the session's region"),
            Self::NoSecurity => f.write_str("no TLS configuration for the host"),
            Self::Relay(failure) => write!(f, "relay: {failure:?}"),
            Self::Failed(error) => write!(f, "{error}"),
            Self::CleanupRequired {
                request_id,
                cause,
                cleanup,
                ..
            } => write!(
                f,
                "{cause}. Could not cancel join request {request_id}: {cleanup}"
            ),
        }
    }
}
impl std::error::Error for ConnectError {}
impl From<OnlineError> for ConnectError {
    fn from(error: OnlineError) -> Self {
        Self::Failed(error)
    }
}
impl From<engine_network::Error> for ConnectError {
    fn from(error: engine_network::Error) -> Self {
        Self::Failed(error.into())
    }
}

struct JoinAttempt {
    request_id: u32,
    /// Session ID and host epoch, known only after the matching Joined response.
    joined: Option<(SessionId, u64)>,
}

struct Flow<'a, E: MessageEndpoint> {
    client: &'a mut OnlineClient<E>,
    idle: &'a mut dyn FnMut(),
    deadline: Instant,
    first_event: usize,
    joining: Option<JoinAttempt>,
    online_closed: bool,
}
impl<'a, E: MessageEndpoint> Flow<'a, E> {
    fn new(client: &'a mut OnlineClient<E>, idle: &'a mut dyn FnMut(), timeout: Duration) -> Self {
        Self {
            first_event: client.deferred_len(),
            client,
            idle,
            deadline: Instant::now() + timeout,
            joining: None,
            online_closed: false,
        }
    }

    fn finish<T>(&mut self, outcome: Result<T, ConnectError>) -> Result<T, ConnectError> {
        let Err(cause) = outcome else { return outcome };
        if let Some(attempt) = self.joining.take()
            && !self.online_closed
            && let Err(cleanup) = self.client.cancel_join(attempt.request_id)
        {
            return Err(ConnectError::CleanupRequired {
                request_id: attempt.request_id,
                session_id: attempt.joined.map(|(id, _)| id),
                cause: Box::new(cause),
                cleanup,
            });
        }
        Err(cause)
    }

    fn pause(&mut self) -> Result<(), ConnectError> {
        if Instant::now() >= self.deadline {
            return Err(ConnectError::Timeout);
        }
        (self.idle)();
        Ok(())
    }
    /// Sends `body` and waits for its answer; an error answer is `Ok`.
    fn exchange(&mut self, body: ClientBody) -> Result<ServerBody, ConnectError> {
        let joining = matches!(body, ClientBody::JoinSession { .. });
        let id = self.client.request(body)?;
        if joining {
            self.joining = Some(JoinAttempt {
                request_id: id,
                joined: None,
            });
        }
        loop {
            if let Some(answer) = self.read_online(Some(id))? {
                return Ok(answer);
            }
            self.pause()?;
        }
    }

    fn observe_reply(&mut self, id: u32, body: &ServerBody) {
        let Some(attempt) = &mut self.joining else {
            return;
        };
        if attempt.request_id != id {
            return;
        }
        match body {
            ServerBody::Joined { session, .. } => {
                attempt.joined = Some((session.id, session.epoch));
            }
            ServerBody::Error { code, .. } if *code != ErrorCode::Internal => self.joining = None,
            _ => {}
        }
    }

    fn invalidation(&mut self, body: &ServerBody) -> Option<ConnectError> {
        let (id, joined_epoch) = self.joining.as_ref()?.joined?;
        match body {
            ServerBody::Kicked { session_id } if *session_id == id => {
                // The server already removed the member. No cancellation is owed.
                self.joining = None;
                Some(ConnectError::Refused {
                    code: ErrorCode::Forbidden,
                    message: REMOVED_MESSAGE.into(),
                })
            }
            ServerBody::HostChanged {
                session_id, epoch, ..
            } if *session_id == id && *epoch > joined_epoch => Some(ConnectError::Refused {
                code: ErrorCode::StaleEpoch,
                message: "host changed during join".into(),
            }),
            _ => None,
        }
    }

    fn read_online(&mut self, wanted: Option<u32>) -> Result<Option<ServerBody>, ConnectError> {
        let mut answer = None;
        let mut closed = None;
        let mut invalidated = None;
        for event in self.client.poll_flow()? {
            if let ClientEvent::Disconnected(reason) = &event {
                closed = Some(reason.clone());
            }
            if let ClientEvent::Notification(body) = &event
                && let Some(error) = self.invalidation(body)
            {
                invalidated = Some(error);
            }
            match event {
                ClientEvent::Response { id, body } if Some(id) == wanted => {
                    // Subsequent notifications can invalidate this reply in the same batch.
                    self.observe_reply(id, &body);
                    answer = Some(body);
                }
                other => self.client.defer(other),
            }
        }
        if let Some(reason) = closed {
            self.online_closed = true;
            return Err(ConnectError::Disconnected(reason));
        }
        if let Some(error) = invalidated {
            return Err(error);
        }
        Ok(answer)
    }
    /// Waits until the host has allocated its side of the channel.
    fn counterpart(
        &mut self,
        socket: &mut RelaySocket<UdpSocket>,
        allocation: AllocationId,
    ) -> Result<SocketAddr, ConnectError> {
        loop {
            self.read_online(None)?;
            socket
                .poll_control()
                .map_err(|e| ConnectError::Failed(e.into()))?;
            match socket.status(allocation) {
                Some(AllocationStatus::Ready { peer }) => return Ok(peer),
                Some(AllocationStatus::Failed(failure)) => {
                    return Err(ConnectError::Relay(failure));
                }
                _ => self.pause()?,
            }
        }
    }
    fn connect(&mut self, quic: &mut impl MessageEndpoint) -> Result<Vec<LinkEvent>, ConnectError> {
        let mut initial = Vec::new();
        loop {
            self.read_online(None)?;
            let mut connected = false;
            for event in quic.poll(PollBudget::default())? {
                match event {
                    LinkEvent::Connected(_) => connected = true,
                    LinkEvent::Disconnected { reason, .. } => {
                        return Err(ConnectError::Disconnected(reason));
                    }
                    LinkEvent::Authenticated(_) => {}
                    message @ LinkEvent::Message { .. } => initial.push(message),
                }
            }
            if connected {
                return Ok(initial);
            }
            self.pause()?;
        }
    }
    fn call(&mut self, body: ClientBody) -> Result<ServerBody, ConnectError> {
        match self.exchange(body)? {
            ServerBody::Error { code, message } => Err(ConnectError::Refused { code, message }),
            other => Ok(other),
        }
    }
}
fn unexpected() -> ConnectError {
    ConnectError::Refused {
        code: ErrorCode::Internal,
        message: "unexpected answer".into(),
    }
}

/// Binds a socket and starts an allocation on `relay` with a relay credential. A host hands the
/// socket to `QuicServer::with_socket`; poll it until [`RelaySocket::status`] is ready otherwise.
///
/// # Errors
///
/// [`ConnectError::Failed`] if the socket or allocation cannot be set up.
pub fn relay_socket(
    relay: SocketAddr,
    credential: &[u8],
) -> Result<(RelaySocket<UdpSocket>, AllocationId), ConnectError> {
    let invalid = |_| ConnectError::Failed(OnlineError::Invalid("relay allocation"));
    let mut socket =
        RelaySocket::new(udp_for(relay)?, relay, RelaySocketConfig::default()).map_err(invalid)?;
    let id = socket.allocate(credential).map_err(invalid)?;
    Ok((socket, id))
}

/// What [`join_by_code`] needs besides the signed-in client.
pub struct JoinOptions<'a> {
    /// The code the host shared.
    pub code: &'a str,
    /// The relays per region.
    pub relays: &'a [Region],
    /// Measured latencies. They do not choose the relay: the host allocates on the relay of the
    /// session's region, which a guess from this side cannot know.
    pub latencies: &'a BTreeMap<String, u16>,
    /// QUIC settings.
    pub quic: QuicClientConfig,
    /// Deadline of the whole call.
    pub timeout: Duration,
}

/// A joined session with its connected game link.
pub struct RelayedSession {
    /// Connected to the host through the relay.
    pub quic: QuicClient,
    /// The joined session.
    pub session: SessionView,
    /// Join token to present to the host.
    pub join_token: Blob,
    /// The region whose relay carries the link.
    pub region: String,
    /// Notifications that arrived during the call.
    pub notifications: Vec<ServerBody>,
    /// Game messages received with the successful handshake, before subsequent QUIC polls.
    pub initial_game_events: Vec<LinkEvent>,
}

fn relay_for<'a>(
    session: &SessionView,
    options: &JoinOptions<'a>,
) -> Result<&'a Region, ConnectError> {
    let chosen = match session.attributes.get(REGION_ATTRIBUTE) {
        Some(name) => options.relays.iter().find(|r| r.name == *name),
        None if options.relays.len() == 1 => options.relays.first(),
        None => None,
    };
    chosen.ok_or(ConnectError::NoRelay)
}

/// Joins the session of `options.code` and returns a connected, relayed QUIC session to its
/// host. `security` builds the TLS configuration for that host, for example by pinning
/// `SessionView::host_fingerprint`. The host must allocate its side of the relay channel when
/// the member joins (see [`relay_socket`]). With more than one relay the session must carry the
/// [`REGION_ATTRIBUTE`] attribute, set by the host (or the server), naming the relay the host
/// allocates on. Without it the call fails with [`ConnectError::NoRelay`]. On failure the
/// client queues a cancellation for this join only, even when its reply is still in flight.
///
/// # Errors
///
/// The [`ConnectError`] of the step that failed; unknown and expired codes are
/// [`ConnectError::Refused`] with `NotFound` and `Expired`. See [`ConnectError::CleanupRequired`]
/// for recovery when a cancellation cannot be queued.
pub fn join_by_code<E: MessageEndpoint>(
    client: &mut OnlineClient<E>,
    options: JoinOptions<'_>,
    security: impl FnOnce(&SessionView) -> Option<QuicClientSecurity>,
    idle: &mut dyn FnMut(),
) -> Result<RelayedSession, ConnectError> {
    let mut flow = Flow::new(client, idle, options.timeout);
    let result = open_relayed_session(&mut flow, options, security);
    flow.finish(result)
}

fn open_relayed_session<E: MessageEndpoint>(
    flow: &mut Flow<'_, E>,
    options: JoinOptions<'_>,
    security: impl FnOnce(&SessionView) -> Option<QuicClientSecurity>,
) -> Result<RelayedSession, ConnectError> {
    let ServerBody::Joined {
        session,
        join_token,
    } = flow.call(ClientBody::JoinSession {
        target: JoinTarget::Code {
            code: options.code.to_owned(),
        },
        candidates: None,
    })?
    else {
        return Err(unexpected());
    };
    let host = session.host.clone().ok_or(ConnectError::NoHost)?;
    let region = relay_for(&session, &options)?;
    let ServerBody::Token {
        kind: TokenKind::Relay,
        session_id,
        epoch,
        token,
    } = flow.call(ClientBody::RequestRelayToken {
        session_id: session.id,
        peer: host,
    })?
    else {
        return Err(unexpected());
    };
    if session_id != session.id || epoch != session.epoch {
        return Err(ConnectError::Refused {
            code: ErrorCode::StaleEpoch,
            message: "relay token does not match the joined session".into(),
        });
    }
    let security = security(&session).ok_or(ConnectError::NoSecurity)?;
    let (mut socket, allocation) = relay_socket(region.relay, &token.0)?;
    let peer = flow.counterpart(&mut socket, allocation)?;
    let mut quic = QuicClient::with_socket(socket, peer, options.quic.clone(), security)?;
    let initial_game_events = flow.connect(&mut quic)?;
    Ok(RelayedSession {
        quic,
        region: region.name.clone(),
        session,
        join_token,
        notifications: flow.client.take_notifications(flow.first_event),
        initial_game_events,
    })
}

/// Joins the first public session matching `filter` that still has room; `None` if none does.
///
/// # Errors
///
/// [`ConnectError::Refused`] for a refusal, a kick after joining or a newer host epoch,
/// [`ConnectError::Disconnected`] on connection loss, [`ConnectError::Timeout`] at the
/// deadline or [`ConnectError::Failed`] for transport or setup errors.
/// See [`ConnectError::CleanupRequired`] for recovery if cancellation cannot be queued.
pub fn quick_join<E: MessageEndpoint>(
    client: &mut OnlineClient<E>,
    filter: SessionFilter,
    timeout: Duration,
    idle: &mut dyn FnMut(),
) -> Result<Option<(SessionView, Blob)>, ConnectError> {
    let mut quick = QuickJoin::with_limits(filter, client.limits());
    let mut flow = Flow::new(client, idle, timeout);
    let result = seek_session(&mut flow, &mut quick);
    flow.finish(result)
}

fn seek_session<E: MessageEndpoint>(
    flow: &mut Flow<'_, E>,
    quick: &mut QuickJoin,
) -> Result<Option<(SessionView, Blob)>, ConnectError> {
    let mut body = quick.start();
    loop {
        match quick.on_response(flow.exchange(body)?) {
            QuickJoinStep::Send(next) => body = next,
            QuickJoinStep::Joined {
                session,
                join_token,
            } => return Ok(Some((session, join_token))),
            QuickJoinStep::NoMatch => return Ok(None),
            QuickJoinStep::Failed { code, message } => {
                return Err(ConnectError::Refused { code, message });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        CertificateBinding, OnlineServer, OnlineService, ServiceConfig, TokenIssuer, TokenVerifier,
        limits::OnlineLimits,
        protocol::{Attributes, CreateSession, Hosting},
        relay::relay_authorizer,
        token::{Scope, TokenRequest, VerifierConfig, fingerprint},
    };
    use engine_net_nat::{RelayLimits, RelayServer, RelayService};
    use engine_net_quic::{QuicServer, QuicServerConfig, QuicServerSecurity};
    use engine_net_voice::{
        JitterConfig, RawPcmCodec, VOICE_DELIVERY, VOICE_LANE, VoiceCodec, VoiceLimits,
        VoiceReceiver, VoiceRouter, VoiceRouting, VoiceSender,
    };
    use engine_network::{CertificateDer, Lane, PrivateKeyDer, SERVER_PEER};
    use rcgen::{CertifiedKey, KeyPair, generate_simple_self_signed};
    use std::{sync::Arc, time::SystemTime};

    #[test]
    fn handshake_preserves_initial_game_messages_and_observes_both_disconnects() {
        use crate::service::tests::Stub;
        let mut client = OnlineClient::new(Stub::default(), OnlineLimits::default()).unwrap();
        let mut game = Stub::default();
        let first = LinkEvent::Message {
            peer: SERVER_PEER,
            lane: Lane::SESSION,
            delivery: engine_network::Delivery::ReliableOrdered,
            payload: vec![1, 2, 3],
        };
        let closed = |why: &str| LinkEvent::Disconnected {
            peer: SERVER_PEER,
            reason: why.into(),
        };
        let mut idle = || {};
        let mut flow = Flow::new(&mut client, &mut idle, Duration::ZERO);
        game.events = vec![LinkEvent::Connected(SERVER_PEER), first.clone()];
        assert_eq!(flow.connect(&mut game).unwrap(), vec![first]);
        game.events = vec![LinkEvent::Connected(SERVER_PEER), closed("game")];
        assert!(
            matches!(flow.connect(&mut game), Err(ConnectError::Disconnected(why)) if why == "game")
        );
        game.events = vec![LinkEvent::Connected(SERVER_PEER)];
        flow.client.endpoint_mut().events = vec![closed("online")];
        assert!(
            matches!(flow.connect(&mut game), Err(ConnectError::Disconnected(why)) if why == "online")
        );
        assert_eq!(
            client.poll().unwrap(),
            vec![ClientEvent::Disconnected("online".into())]
        );
    }

    struct Identity {
        cert: CertificateDer<'static>,
        key: PrivateKeyDer<'static>,
    }
    fn identity(name: &str) -> Identity {
        let CertifiedKey { cert, signing_key }: CertifiedKey<KeyPair> =
            generate_simple_self_signed(vec![name.into()]).unwrap();
        Identity {
            cert: cert.der().clone(),
            key: PrivateKeyDer::Pkcs8(signing_key.serialize_der().into()),
        }
    }
    fn pcm_codec() -> engine_net_voice::Result<Box<dyn VoiceCodec>> {
        Ok(Box::new(RawPcmCodec::new(8_000, 20)?))
    }
    fn loopback() -> SocketAddr {
        SocketAddr::from(([127, 0, 0, 1], 0))
    }
    fn client_security(id: &Identity, server: &Identity, name: &str) -> QuicClientSecurity {
        QuicClientSecurity::new(
            name,
            [server.cert.clone()],
            vec![id.cert.clone()],
            id.key.clone_key(),
        )
        .unwrap()
    }

    /// Online service, relay and the host player with its game server, pumped on one thread.
    struct World {
        server: OnlineServer<QuicServer>,
        relay: RelayService<UdpSocket>,
        host: OnlineClient<QuicClient>,
        responses: Vec<(u32, ServerBody)>,
        session: u64,
        relay_request: Option<u32>,
        game: Option<QuicServer>,
        heard: Vec<(Lane, Vec<u8>)>,
        ids: [Identity; 3],
    }
    impl World {
        fn pump(&mut self) {
            self.server.poll().unwrap();
            self.relay.poll(256).unwrap();
            for event in self.host.poll().unwrap() {
                match event {
                    ClientEvent::Response { id, body } => {
                        if Some(id) == self.relay_request
                            && let ServerBody::Token { token, .. } = &body
                        {
                            let [game, _, joiner] = &self.ids;
                            let security = QuicServerSecurity::new(
                                vec![game.cert.clone()],
                                game.key.clone_key(),
                                [joiner.cert.clone()],
                                |_, _| true,
                            )
                            .unwrap();
                            let addr = self.relay.local_addr().unwrap();
                            let (socket, _) = relay_socket(addr, &token.0).unwrap();
                            self.game = Some(
                                QuicServer::with_socket(
                                    socket,
                                    QuicServerConfig::default(),
                                    security,
                                )
                                .unwrap(),
                            );
                        } else {
                            self.responses.push((id, body));
                        }
                    }
                    ClientEvent::Notification(ServerBody::MemberJoined { member, .. }) => {
                        let request = ClientBody::RequestRelayToken {
                            session_id: self.session,
                            peer: member.player,
                        };
                        self.relay_request = Some(self.host.request(request).unwrap());
                    }
                    _ => {}
                }
            }
            if let Some(game) = &mut self.game {
                for event in game.poll(PollBudget::default()).unwrap() {
                    if let LinkEvent::Message { lane, payload, .. } = event {
                        self.heard.push((lane, payload));
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        fn until(&mut self, mut done: impl FnMut(&mut Self) -> bool) {
            let start = Instant::now();
            while !done(self) {
                assert!(start.elapsed() < Duration::from_secs(20), "timed out");
                self.pump();
            }
        }
        fn call(&mut self, body: ClientBody) -> ServerBody {
            let id = self.host.request(body).unwrap();
            self.until(|w| w.responses.iter().any(|(of, _)| *of == id));
            let at = self.responses.iter().position(|(of, _)| *of == id).unwrap();
            self.responses.remove(at).1
        }
    }

    /// The world, the joiner's still connecting client, its connect tokens and the server
    /// identities.
    struct Setup {
        world: World,
        joiner: OnlineClient<QuicClient>,
        joiner_token: Vec<u8>,
        host_token: Vec<u8>,
    }
    fn setup() -> Setup {
        let online = identity("localhost");
        // The host's certificate (also its game server's) and the joiner's.
        let ids = [
            identity("game-host"),
            identity("game-host"),
            identity("joiner"),
        ];
        let key = TokenIssuer::generate_pkcs8().unwrap();
        let issuer = || TokenIssuer::from_pkcs8("k1", "test", &key, 3600).unwrap();
        let verifier = Arc::new(
            TokenVerifier::new(VerifierConfig::default(), [issuer().trusted_key()]).unwrap(),
        );
        let binding = CertificateBinding::new(16, Duration::from_secs(30));
        let security = QuicServerSecurity::new(
            vec![online.cert.clone()],
            online.key.clone_key(),
            ids.iter().map(|i| i.cert.clone()),
            binding.authorize_verified(),
        )
        .unwrap();
        let endpoint = QuicServer::bind(loopback(), QuicServerConfig::default(), security).unwrap();
        let addr = endpoint.local_addr().unwrap();
        let cfg = ServiceConfig {
            relay_audience: Some("engine-relay".into()),
            ..ServiceConfig::default()
        };
        let service = OnlineService::new(cfg, issuer(), verifier.clone()).unwrap();
        let udp = UdpSocket::bind(loopback()).unwrap();
        udp.set_nonblocking(true).unwrap();
        let relay = RelayServer::new(
            Instant::now(),
            RelayLimits::default(),
            relay_authorizer(verifier, "engine-relay"),
        )
        .unwrap();
        let connect = |id: &Identity| {
            let security = client_security(id, &online, "localhost");
            let link = QuicClient::connect(addr, QuicClientConfig::default(), security).unwrap();
            OnlineClient::new(link, OnlineLimits::default()).unwrap()
        };
        let token = |id: &Identity, subject: &str| {
            let now = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_secs();
            issuer()
                .issue(
                    &TokenRequest {
                        audience: "engine-online",
                        subject,
                        session: None,
                        cert_sha256: fingerprint(id.cert.as_ref()),
                        lifetime_secs: 600,
                        scopes: vec![Scope::Connect],
                    },
                    now,
                )
                .unwrap()
        };
        let host = connect(&ids[0]);
        let joiner = connect(&ids[2]);
        let joiner_token = token(&ids[2], "bob");
        let host_token = token(&ids[0], "alice");
        let world = World {
            server: OnlineServer::new(endpoint, service, binding),
            relay: RelayService::new(udp, relay),
            host,
            responses: Vec::new(),
            session: 0,
            relay_request: None,
            game: None,
            heard: Vec::new(),
            ids,
        };
        Setup {
            world,
            joiner,
            joiner_token,
            host_token,
        }
    }

    #[test]
    fn one_call_turns_a_join_code_into_a_relayed_quic_session_carrying_the_voice_lane() {
        let Setup {
            mut world,
            mut joiner,
            joiner_token,
            host_token,
        } = setup();
        world.until(|w| w.host.endpoint().connected_peers().contains(&SERVER_PEER));
        world.call(ClientBody::Hello {
            token: Blob(host_token),
        });
        let ServerBody::SessionCreated { session, .. } =
            world.call(ClientBody::CreateSession(CreateSession {
                name: "room".into(),
                mode: "duel".into(),
                capacity: 4,
                private: true,
                attributes: Attributes::new(),
                candidates: None,
            }))
        else {
            panic!("create failed");
        };
        world.session = session.id;
        let start = Instant::now();
        while !joiner.endpoint().connected_peers().contains(&SERVER_PEER) {
            assert!(start.elapsed() < Duration::from_secs(20), "timed out");
            joiner.poll().unwrap();
            world.pump();
        }
        joiner.hello(&joiner_token).unwrap();

        let relays = [Region {
            name: "eu".into(),
            relay: world.relay.local_addr().unwrap(),
        }];
        let latencies = BTreeMap::new();
        let [game, _, _] = &world.ids;
        let game = Identity {
            cert: game.cert.clone(),
            key: game.key.clone_key(),
        };
        let me = Identity {
            cert: world.ids[2].cert.clone(),
            key: world.ids[2].key.clone_key(),
        };
        let code = session.code.clone().unwrap();
        let mut joined = join_by_code(
            &mut joiner,
            JoinOptions {
                code: &code,
                relays: &relays,
                latencies: &latencies,
                quic: QuicClientConfig::default(),
                timeout: Duration::from_secs(20),
            },
            |_| Some(client_security(&me, &game, "game-host")),
            &mut || world.pump(),
        )
        .unwrap();
        assert_eq!(joined.session.id, session.id);
        assert_eq!(joined.region, "eu");

        // Session voice as the joiner sends it.
        let limits = VoiceLimits::default();
        let mut sender = VoiceSender::new(pcm_codec().unwrap(), limits.clone(), 0).unwrap();
        let frame: Vec<i16> = (0..160).map(|i| i * 100).collect();
        let start = Instant::now();
        while world.heard.is_empty() {
            assert!(start.elapsed() < Duration::from_secs(20), "no voice");
            let packet = sender.encode_frame(&frame, None, true).unwrap();
            joined
                .quic
                .send(SERVER_PEER, VOICE_LANE, VOICE_DELIVERY, &packet)
                .unwrap();
            joined.quic.poll(PollBudget::default()).unwrap();
            world.pump();
        }
        // The game server routes it to its own listener, whose receiver plays it out.
        let (lane, uplink) = world.heard[0].clone();
        assert_eq!(lane, VOICE_LANE);
        let (listener, speaker) = (1, 2);
        let mut router = VoiceRouter::new(limits.clone(), VoiceRouting::Global).unwrap();
        router.add_peer(listener);
        router.add_peer(speaker);
        let routed = router.route(speaker, &uplink, 0.0).unwrap();
        assert_eq!(routed.len(), 1);
        assert_eq!(routed[0].0, listener);
        let mut receiver =
            VoiceReceiver::new(limits, JitterConfig::default(), Box::new(pcm_codec)).unwrap();
        receiver.receive(&routed[0].1, 0.0).unwrap();
        // One frame interval later, the jitter buffer's starting delay.
        let played = receiver.pull(20.0);
        assert_eq!(played.len(), 1);
        assert_eq!(played[0].speaker, speaker);
        assert!(!played[0].concealed);
        assert_eq!(played[0].pcm, frame);
    }

    #[test]
    fn a_relay_is_never_guessed_from_latencies_when_several_are_configured() {
        let relays = ["eu", "us"].map(|name| Region {
            name: name.into(),
            relay: loopback(),
        });
        let latencies = BTreeMap::from([("eu".to_owned(), 90), ("us".to_owned(), 10)]);
        let options = JoinOptions {
            code: "",
            relays: &relays,
            latencies: &latencies,
            quic: QuicClientConfig::default(),
            timeout: Duration::from_secs(1),
        };
        let mut session = SessionView {
            id: 1,
            name: "room".into(),
            mode: "duel".into(),
            capacity: 4,
            private: true,
            hosting: Hosting::Player,
            epoch: 1,
            host: Some("alice".into()),
            host_fingerprint: None,
            attributes: Attributes::new(),
            members: Vec::new(),
            code: None,
        };
        assert!(matches!(
            relay_for(&session, &options),
            Err(ConnectError::NoRelay)
        ));
        session
            .attributes
            .insert(REGION_ATTRIBUTE.into(), "eu".into());
        assert_eq!(relay_for(&session, &options).unwrap().name, "eu");
    }
}
