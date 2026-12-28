//! Sign-in, sanctions, deletion, limits and chat through the service with an explicit clock.
use super::*;
use crate::{CertificateBinding, OnlineServer};
use crate::{
    protocol::{
        Blob, ChatTarget, ClientEnvelope, CreateSession, Credential, JoinTarget, SessionView,
        TicketSpec,
    },
    test_dir::Dir,
    token::{
        VerifierConfig,
        provider::testing::{Es256Issuer, SECRET, claims, custom, hs256, openid},
    },
};
use engine_network::{
    Delivery, Lane, LinkEvent, LinkStats, MessageEndpoint, PollBudget, TransportKind,
    TransportSecurity,
};
use std::{net::SocketAddr, sync::Mutex};

mod flows;
mod identity;
mod versions;

const UNIX: u64 = 1_800_000_000;

struct Sim {
    service: OnlineService,
    now: Now,
    next_id: u32,
    sent: Vec<(PeerId, u32, ServerBody)>,
    disconnected: Vec<PeerId>,
}
impl Sim {
    fn with_service(service: OnlineService) -> Self {
        Self {
            service,
            now: Now {
                mono_ms: 1_000,
                unix_secs: UNIX,
            },
            next_id: 0,
            sent: Vec::new(),
            disconnected: Vec::new(),
        }
    }
    /// A service over the files of `dir`, as a freshly started server.
    fn open(key: &[u8], dir: &Dir, policy: SignInPolicy) -> Self {
        let sanctions = SanctionStore::open(dir.file("sanctions.json")).unwrap();
        let accounts =
            Accounts::open(policy, Some(dir.file("identities.json")), sanctions).unwrap();
        Self::with_service(plain_service(key, ServiceConfig::default()).with_accounts(accounts))
    }
    fn drain(&mut self) {
        let limits = OnlineLimits::default();
        for action in self.service.drain_actions() {
            match action {
                Action::Send { peer, payload } => {
                    let envelope = ServerEnvelope::decode(&payload, &limits).unwrap();
                    self.sent.push((peer, envelope.id, envelope.body));
                }
                Action::Disconnect { peer, .. } => self.disconnected.push(peer),
            }
        }
    }
    fn connect(&mut self, peer: PeerId) {
        self.service.on_connected(
            peer,
            Some(crate::token::fingerprint(&peer.to_be_bytes())),
            self.now,
        );
        self.drain();
    }
    fn request(&mut self, peer: PeerId, body: ClientBody) -> ServerBody {
        self.next_id += 1;
        let id = self.next_id;
        let envelope = ClientEnvelope {
            v: PROTOCOL_VERSION,
            id,
            body,
        };
        let payload = envelope.encode(&OnlineLimits::default()).unwrap();
        self.service.on_message(peer, &payload, self.now);
        self.drain();
        let at = self
            .sent
            .iter()
            .position(|(to, of, _)| *to == peer && *of == id)
            .expect("an answer");
        self.sent.remove(at).2
    }
    fn sign_in(&mut self, peer: PeerId, credential: Credential) -> ServerBody {
        self.connect(peer);
        self.request(peer, ClientBody::SignIn { credential })
    }
    /// Signs in and says hello; returns the subject.
    fn login(&mut self, peer: PeerId, credential: Credential) -> String {
        let ServerBody::SignedIn { subject, token, .. } = self.sign_in(peer, credential) else {
            panic!("sign-in refused");
        };
        let hello = self.request(peer, ClientBody::Hello { token });
        assert!(
            matches!(&hello, ServerBody::HelloOk { subject: s, .. } if *s == subject),
            "{hello:?}"
        );
        subject
    }
    fn notifications(&mut self, peer: PeerId) -> Vec<ServerBody> {
        let mine = self
            .sent
            .iter()
            .filter(|(to, id, _)| *to == peer && *id == 0)
            .map(|(_, _, body)| body.clone())
            .collect();
        self.sent.retain(|(to, id, _)| *to != peer || *id != 0);
        mine
    }
}

fn plain_service(key: &[u8], cfg: ServiceConfig) -> OnlineService {
    let issuer = TokenIssuer::from_pkcs8("k1", "test", key, 24 * 3600).unwrap();
    let verifier =
        Arc::new(TokenVerifier::new(VerifierConfig::default(), [issuer.trusted_key()]).unwrap());
    OnlineService::new(cfg, issuer, verifier).unwrap()
}
fn key() -> Vec<u8> {
    TokenIssuer::generate_pkcs8().unwrap().to_vec()
}
fn guests() -> SignInPolicy {
    SignInPolicy {
        anonymous: true,
        attempts_per_address: 1_000,
        ..SignInPolicy::default()
    }
}
fn guest(byte: u8) -> Credential {
    Credential::Guest {
        secret: Blob(vec![byte; DEVICE_SECRET_BYTES]),
    }
}
fn error_of(body: &ServerBody) -> (ErrorCode, &str) {
    match body {
        ServerBody::Error { code, message } => (*code, message),
        other => panic!("expected an error, got {other:?}"),
    }
}
fn room(private: bool) -> ClientBody {
    ClientBody::CreateSession(CreateSession {
        name: "room".into(),
        mode: "duel".into(),
        capacity: 4,
        private,
        attributes: BTreeMap::new(),
        candidates: None,
    })
}
fn created(body: ServerBody) -> SessionView {
    match body {
        ServerBody::SessionCreated { session, .. } => session,
        other => panic!("expected a session, got {other:?}"),
    }
}
fn ticket() -> ClientBody {
    ClientBody::EnqueueTicket(TicketSpec {
        mode: "duel".into(),
        region: "eu".into(),
        rating: 1000,
        party_size: 1,
        attributes: BTreeMap::new(),
        latencies: BTreeMap::new(),
        candidates: None,
    })
}
fn join(session: SessionId) -> ClientBody {
    ClientBody::JoinSession {
        target: JoinTarget::Id {
            session_id: session,
        },
        candidates: None,
    }
}
fn sanction(dir: &Dir, subject: &str, kind: SanctionKind, until: Option<u64>) {
    SanctionStore::open(dir.file("sanctions.json"))
        .unwrap()
        .set(Sanction {
            subject: subject.into(),
            kind,
            reason: "cheating".into(),
            created: UNIX,
            until,
        })
        .unwrap();
}

#[test]
fn a_device_secret_is_a_guest_identity_that_survives_restarts_and_is_stored_hashed() {
    let dir = Dir::new("guest");
    let key = key();
    let secret_path = dir.file("device-secret");
    let first = crate::DeviceSecret::load_or_create(&secret_path).unwrap();
    let mut sim = Sim::open(&key, &dir, guests());
    let subject = sim.login(1, first.credential());
    drop(sim);
    // Client and server restart.
    let again = crate::DeviceSecret::load_or_create(&secret_path).unwrap();
    let mut sim = Sim::open(&key, &dir, guests());
    assert_eq!(sim.login(2, again.credential()), subject);
    // Another secret, or what the server stored, is another identity.
    assert_ne!(sim.login(3, guest(9)), subject);
    let secret = std::fs::read(&secret_path).unwrap();
    let hash = ring::digest::digest(&ring::digest::SHA256, &secret);
    let stolen = Credential::Guest {
        secret: Blob(hash.as_ref().to_vec()),
    };
    assert_ne!(sim.login(4, stolen), subject);
    drop(sim);
    let stored = std::fs::read_to_string(dir.file("identities.json")).unwrap();
    let encode = |bytes: &[u8]| {
        base64::Engine::encode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, bytes)
    };
    assert!(stored.contains(&encode(hash.as_ref())));
    assert!(!stored.contains(&encode(&secret)));
}

#[test]
fn custom_and_openid_tokens_are_exchanged_for_engine_tokens_and_bad_ones_refused() {
    let dir = Dir::new("providers");
    let es = Es256Issuer::new();
    let policy = SignInPolicy {
        providers: vec![custom(), openid(&es)],
        attempts_per_address: 1_000,
        ..SignInPolicy::default()
    };
    let mut sim = Sim::open(&key(), &dir, policy);
    let provider = |name: &str, token: String| Credential::Provider {
        provider: name.into(),
        token: Blob(token.into_bytes()),
    };
    let studio = |aud: &str, exp| claims("studio-backend", aud, "u1", exp);
    let oidc = |aud: &str, exp| claims("https://issuer.test", aud, "u1", exp);
    let a = sim.login(
        1,
        provider("studio", hs256(SECRET, &studio("game", UNIX + 60))),
    );
    let b = sim.login(2, provider("oidc", es.sign(&oidc("game", UNIX + 60))));
    assert_ne!(a, b);
    let bad = [
        provider("studio", hs256(&[1; 32], &studio("game", UNIX + 60))),
        provider("studio", hs256(SECRET, &studio("other", UNIX + 60))),
        provider("studio", hs256(SECRET, &studio("game", UNIX - 3600))),
        provider("oidc", Es256Issuer::new().sign(&oidc("game", UNIX + 60))),
        provider("oidc", es.sign(&oidc("other", UNIX + 60))),
        provider("oidc", es.sign(&oidc("game", UNIX - 3600))),
    ];
    for (peer, credential) in (10..).zip(bad) {
        let answer = sim.sign_in(peer, credential);
        assert_eq!(error_of(&answer).0, ErrorCode::Unauthorized);
        assert!(sim.disconnected.contains(&peer));
    }
}

#[test]
fn a_ban_survives_restarts_and_ends_at_expiry_or_when_lifted() {
    let dir = Dir::new("ban");
    let key = key();
    let mut sim = Sim::open(&key, &dir, guests());
    let subject = sim.login(1, guest(1));
    sanction(&dir, &subject, SanctionKind::Ban, Some(UNIX + 100));
    // The connected player is removed at the next tick.
    sim.now.mono_ms += 2_000;
    sim.service.tick(sim.now);
    sim.drain();
    assert!(sim.disconnected.contains(&1));
    drop(sim);
    let mut sim = Sim::open(&key, &dir, guests());
    let answer = sim.sign_in(2, guest(1));
    assert_eq!(
        error_of(&answer),
        (ErrorCode::Forbidden, "banned until 1800000100: cheating")
    );
    sim.now.unix_secs = UNIX + 100;
    assert_eq!(sim.login(3, guest(1)), subject);
    sanction(&dir, &subject, SanctionKind::Ban, None);
    let answer = sim.sign_in(4, guest(1));
    assert_eq!(
        error_of(&answer),
        (ErrorCode::Forbidden, "banned: cheating")
    );
    let mut admin = SanctionStore::open(dir.file("sanctions.json")).unwrap();
    assert_eq!(admin.lift(&subject, Some(SanctionKind::Ban)).unwrap(), 1);
    assert_eq!(sim.login(5, guest(1)), subject);
}

#[test]
fn a_restricted_identity_signs_in_but_neither_matchmakes_nor_enters_lobbies() {
    let dir = Dir::new("restrict");
    let mut sim = Sim::open(&key(), &dir, guests());
    sim.login(1, guest(1));
    let session = created(sim.request(1, room(false)));
    let subject = sim.login(2, guest(2));
    sim.request(2, ticket());
    sanction(&dir, &subject, SanctionKind::Restrict, None);
    sim.now.mono_ms += 2_000;
    sim.service.tick(sim.now);
    sim.drain();
    assert!(
        sim.notifications(2)
            .iter()
            .any(|n| matches!(n, ServerBody::TicketExpired { .. }))
    );
    for request in [ticket(), join(session.id), room(false)] {
        let answer = sim.request(2, request);
        assert_eq!(
            error_of(&answer),
            (ErrorCode::Forbidden, "restricted: cheating")
        );
    }
    // Still signed in, and able to sign in again.
    assert_eq!(sim.login(3, guest(2)), subject);
}

#[test]
fn no_client_request_reaches_a_sanction_operation() {
    let dir = Dir::new("ops");
    let mut sim = Sim::open(&key(), &dir, guests());
    let subject = sim.login(1, guest(1));
    for kind in ["ban", "restrict", "lift", "sanctions"] {
        let raw = format!(
            r#"{{"v":2,"id":99,"body":{{"type":"{kind}","subject":"{subject}","reason":"x"}}}}"#
        );
        sim.service.on_message(1, raw.as_bytes(), sim.now);
        sim.drain();
        let (_, _, answer) = sim.sent.pop().unwrap();
        assert_eq!(error_of(&answer).0, ErrorCode::BadRequest);
    }
    assert!(!dir.file("sanctions.json").exists());
}

#[test]
fn deletion_needs_the_identitys_own_credential_and_keeps_its_ban() {
    let dir = Dir::new("delete");
    let mut sim = Sim::open(&key(), &dir, guests());
    let victim = sim.login(1, guest(1));
    sim.login(2, guest(2));
    let delete = |subject: &str, byte| ClientBody::DeleteAccount {
        subject: subject.into(),
        credential: guest(byte),
    };
    let answer = sim.request(2, delete(&victim, 2));
    assert_eq!(error_of(&answer).0, ErrorCode::Forbidden);
    assert!(sim.service.accounts().unwrap().contains(&victim));
    sanction(&dir, &victim, SanctionKind::Ban, None);
    // A banned player may still delete the account, without signing in.
    sim.connect(3);
    let answer = sim.request(3, delete(&victim, 1));
    assert!(
        matches!(answer, ServerBody::AccountDeleted { .. }),
        "{answer:?}"
    );
    assert!(!sim.service.accounts().unwrap().contains(&victim));
    assert!(sim.disconnected.contains(&1));
    let stored = std::fs::read_to_string(dir.file("identities.json")).unwrap();
    assert!(!stored.contains(&victim));
    let answer = sim.sign_in(4, guest(1));
    assert_eq!(error_of(&answer).0, ErrorCode::Forbidden);
}

/// A directory the test keeps a handle on while the service owns it.
#[derive(Clone)]
struct SharedDirectory(Arc<Mutex<InMemoryDirectory>>);
impl PlayerDirectory for SharedDirectory {
    fn rating(&self, subject: &str) -> Option<i32> {
        self.0.lock().unwrap().rating(subject)
    }
    fn is_banned(&self, subject: &str) -> bool {
        self.0.lock().unwrap().is_banned(subject)
    }
    fn supports_deletion(&self) -> bool {
        true
    }
    fn forget(&mut self, subject: &str) {
        self.0.lock().unwrap().forget(subject);
    }
}

#[test]
fn deletion_removes_player_data() {
    let dir = Dir::new("delete-data");
    let directory = SharedDirectory(Arc::new(Mutex::new(InMemoryDirectory::new(4))));
    let accounts = Accounts::open(
        guests(),
        Some(dir.file("identities.json")),
        SanctionStore::open(dir.file("sanctions.json")).unwrap(),
    )
    .unwrap();
    let mut sim = Sim::with_service(
        plain_service(&key(), ServiceConfig::default())
            .with_accounts(accounts)
            .with_directory(Box::new(directory.clone())),
    );
    let victim = sim.login(1, guest(1));
    sim.login(2, guest(2));
    {
        let mut data = directory.0.lock().unwrap();
        assert!(data.set_rating(&victim, 1200));
        assert!(data.ban(&victim));
    }
    let delete = |byte| ClientBody::DeleteAccount {
        subject: victim.clone(),
        credential: guest(byte),
    };
    let answer = sim.request(2, delete(2));
    assert_eq!(error_of(&answer).0, ErrorCode::Forbidden);
    assert_eq!(directory.rating(&victim), Some(1200));
    let answer = sim.request(1, delete(1));
    assert!(
        matches!(answer, ServerBody::AccountDeleted { .. }),
        "{answer:?}"
    );
    assert_eq!(directory.rating(&victim), None);
    assert!(directory.is_banned(&victim));
}

#[test]
fn sign_in_is_limited_per_address() {
    let dir = Dir::new("rate");
    let policy = SignInPolicy {
        anonymous: true,
        attempts_per_address: 2,
        ..SignInPolicy::default()
    };
    let mut sim = Sim::open(&key(), &dir, policy);
    let from = |sim: &mut Sim, peer: PeerId, last: u8| {
        sim.connect(peer);
        sim.service
            .set_peer_address(peer, IpAddr::from([10, 0, 0, last]));
        sim.request(
            peer,
            ClientBody::SignIn {
                credential: guest(1),
            },
        )
    };
    for peer in [1, 2] {
        assert!(matches!(
            from(&mut sim, peer, 1),
            ServerBody::SignedIn { .. }
        ));
    }
    let answer = from(&mut sim, 3, 1);
    assert_eq!(error_of(&answer).0, ErrorCode::RateLimited);
    assert!(matches!(from(&mut sim, 4, 2), ServerBody::SignedIn { .. }));
    sim.now.mono_ms += 60_000;
    assert!(matches!(from(&mut sim, 5, 1), ServerBody::SignedIn { .. }));
}

#[test]
fn stored_identities_are_capped_and_idle_guests_expire() {
    let dir = Dir::new("cap");
    let policy = SignInPolicy {
        max_identities: 2,
        guest_idle_expiry_secs: 1_000,
        ..guests()
    };
    let mut sim = Sim::open(&key(), &dir, policy);
    for peer in [1, 2] {
        let answer = sim.sign_in(peer, guest(peer as u8));
        assert!(matches!(answer, ServerBody::SignedIn { .. }));
    }
    let answer = sim.sign_in(3, guest(3));
    assert_eq!(error_of(&answer).0, ErrorCode::LimitExceeded);
    sim.now.unix_secs += 1_000;
    let answer = sim.sign_in(4, guest(3));
    assert!(matches!(answer, ServerBody::SignedIn { .. }), "{answer:?}");
    assert_eq!(sim.service.accounts().unwrap().len(), 1);
}

#[test]
fn sign_in_is_off_unless_configured_and_token_sign_in_is_unchanged() {
    let key = key();
    let credentials = [
        guest(1),
        Credential::Provider {
            provider: "studio".into(),
            token: Blob(b"x".to_vec()),
        },
    ];
    let dir = Dir::new("off");
    for sim in [
        &mut Sim::with_service(plain_service(&key, ServiceConfig::default())),
        &mut Sim::open(&key, &dir, SignInPolicy::default()),
    ] {
        for (peer, credential) in (1..).zip(credentials.clone()) {
            let answer = sim.sign_in(peer, credential);
            assert_eq!(error_of(&answer).0, ErrorCode::Unsupported);
        }
        let issuer = TokenIssuer::from_pkcs8("k1", "test", &key, 3600).unwrap();
        let token = issuer
            .issue(
                &crate::token::TokenRequest {
                    audience: "engine-online",
                    subject: "alice",
                    session: None,
                    cert_sha256: crate::token::fingerprint(&9u64.to_be_bytes()),
                    lifetime_secs: 60,
                    scopes: vec![Scope::Connect],
                },
                UNIX,
            )
            .unwrap();
        sim.connect(9);
        let hello = sim.request(9, ClientBody::Hello { token: Blob(token) });
        assert!(matches!(hello, ServerBody::HelloOk { .. }), "{hello:?}");
    }
}

#[test]
fn the_documentation_says_anonymous_bans_are_evadable() {
    let doc = include_str!("../../../../docs/online-services.md");
    assert!(doc.contains("Bans on anonymous identities are evadable"));
}

/// Two players in one session (peers 1 and 2) and one outside it (peer 3).
fn chat_world(chat: bool) -> (Sim, SessionId, [String; 3]) {
    let mut cfg = ServiceConfig::default();
    cfg.limits.chat_enabled = chat;
    let accounts = Accounts::open(guests(), None, SanctionStore::in_memory()).unwrap();
    let mut sim = Sim::with_service(plain_service(&key(), cfg).with_accounts(accounts));
    let names = [1, 2, 3].map(|p| sim.login(u64::from(p), guest(p)));
    let session = created(sim.request(1, room(false))).id;
    sim.request(2, join(session));
    sim.sent.clear();
    (sim, session, names)
}
fn say(target: ChatTarget, text: &str) -> ClientBody {
    ClientBody::Chat {
        target,
        text: text.into(),
    }
}

#[test]
fn chat_is_off_in_a_default_configuration_and_so_is_lan_advertising() {
    let limits = OnlineLimits::default();
    assert!(!limits.chat_enabled);
    assert!(!limits.lan_advertising);
    let (mut sim, session, _) = chat_world(false);
    let answer = sim.request(
        1,
        say(
            ChatTarget::Lobby {
                session_id: session,
            },
            "hi",
        ),
    );
    assert_eq!(error_of(&answer).0, ErrorCode::Unsupported);
    assert!(sim.notifications(2).is_empty());
}

#[test]
fn chat_reaches_only_its_recipients_and_names_the_sender_itself() {
    let (mut sim, session, [one, two, three]) = chat_world(true);
    let lobby = ChatTarget::Lobby {
        session_id: session,
    };
    assert_eq!(sim.request(1, say(lobby.clone(), "hi")), ServerBody::Ack {});
    let heard = ServerBody::Chat {
        from: one.clone(),
        target: lobby.clone(),
        text: "hi".into(),
    };
    assert_eq!(sim.notifications(2), vec![heard]);
    assert!(sim.notifications(1).is_empty() && sim.notifications(3).is_empty());

    let direct = ChatTarget::Player {
        player: two.clone(),
    };
    assert_eq!(sim.request(1, say(direct, "psst")), ServerBody::Ack {});
    assert!(matches!(&sim.notifications(2)[..], [ServerBody::Chat { from, .. }] if *from == one));
    assert!(sim.notifications(3).is_empty());

    // A stranger can neither be messaged nor write to the lobby.
    let answer = sim.request(1, say(ChatTarget::Player { player: three }, "x"));
    assert_eq!(error_of(&answer).0, ErrorCode::NotFound);
    let answer = sim.request(3, say(lobby.clone(), "x"));
    assert_eq!(error_of(&answer).0, ErrorCode::NotFound);

    let mute = ClientBody::SetMuted {
        player: one,
        muted: true,
    };
    assert_eq!(sim.request(2, mute), ServerBody::Ack {});
    assert_eq!(sim.request(1, say(lobby, "muted")), ServerBody::Ack {});
    assert!(sim.notifications(2).is_empty());
}

#[test]
fn chat_refuses_spoofed_malformed_oversized_and_too_frequent_messages() {
    let (mut sim, session, [_, two, _]) = chat_world(true);
    let lobby = ChatTarget::Lobby {
        session_id: session,
    };
    let spoofed = format!(
        r#"{{"v":2,"id":50,"body":{{"type":"chat","from":"{two}","target":{{"to":"lobby","session_id":{session}}},"text":"x"}}}}"#
    );
    sim.service.on_message(1, spoofed.as_bytes(), sim.now);
    sim.drain();
    let (_, _, answer) = sim.sent.pop().unwrap();
    assert_eq!(error_of(&answer).0, ErrorCode::BadRequest);
    let answer = sim.request(1, say(lobby.clone(), "a\u{202e}b"));
    assert_eq!(error_of(&answer).0, ErrorCode::BadRequest);
    let answer = sim.request(1, say(lobby.clone(), &"x".repeat(257)));
    assert_eq!(error_of(&answer).0, ErrorCode::TooLarge);
    assert!(sim.notifications(2).is_empty());
    // The burst of five is used up by the two refused texts above and three more.
    for _ in 0..3 {
        assert_eq!(sim.request(1, say(lobby.clone(), "ok")), ServerBody::Ack {});
    }
    let answer = sim.request(1, say(lobby, "too fast"));
    assert_eq!(error_of(&answer).0, ErrorCode::RateLimited);
    assert_eq!(sim.notifications(2).len(), 3);
}

#[test]
fn member_attributes_reach_all_members_and_only_their_owner_writes_them() {
    let (mut sim, session, [one, two, _]) = chat_world(false);
    let set = |player: &str, value: &str| ClientBody::SetMemberAttributes {
        session_id: session,
        player: player.into(),
        attributes: BTreeMap::from([("loadout".into(), value.into())]),
    };
    assert_eq!(sim.request(1, set(&one, "bow")), ServerBody::Ack {});
    for peer in [1, 2] {
        assert!(matches!(
            &sim.notifications(peer)[..],
            [ServerBody::MemberAttributes { player, attributes, .. }]
                if *player == one && attributes["loadout"] == "bow"
        ));
    }
    let answer = sim.request(3, set(&one, "x"));
    assert_eq!(error_of(&answer).0, ErrorCode::NotFound);
    let answer = sim.request(2, set(&one, "x"));
    assert_eq!(error_of(&answer).0, ErrorCode::Forbidden);
    // Within the per-value limit of 64 bytes but over the member's total of 128.
    let big = ClientBody::SetMemberAttributes {
        session_id: session,
        player: two,
        attributes: (0..3).map(|i| (format!("k{i}"), "v".repeat(60))).collect(),
    };
    let answer = sim.request(2, big);
    assert_eq!(error_of(&answer).0, ErrorCode::BadRequest);
    assert!(sim.notifications(1).is_empty());
    // A later joiner is told what is already set.
    sim.request(3, join(session));
    assert!(
        sim.notifications(3)
            .iter()
            .any(|n| matches!(n, ServerBody::MemberAttributes { player, .. } if *player == one))
    );
}

#[test]
fn unknown_and_expired_join_codes_are_typed_and_guessing_is_rate_limited() {
    let mut cfg = ServiceConfig::default();
    cfg.limits.join_code_ttl_ms = 10_000;
    let accounts = Accounts::open(guests(), None, SanctionStore::in_memory()).unwrap();
    let mut sim = Sim::with_service(plain_service(&key(), cfg).with_accounts(accounts));
    sim.login(1, guest(1));
    sim.login(2, guest(2));
    let code = created(sim.request(1, room(true))).code.unwrap();
    let by_code = |code: &str| ClientBody::JoinSession {
        target: JoinTarget::Code { code: code.into() },
        candidates: None,
    };
    let answer = sim.request(2, by_code("AAAAAAAAAAAAAAAA"));
    assert_eq!(error_of(&answer).0, ErrorCode::NotFound);
    sim.now.mono_ms += 10_000;
    let answer = sim.request(2, by_code(&code));
    assert_eq!(error_of(&answer).0, ErrorCode::Expired);
    for _ in 0..3 {
        sim.request(2, by_code("BBBBBBBBBBBBBBBB"));
    }
    let answer = sim.request(2, by_code("BBBBBBBBBBBBBBBB"));
    assert_eq!(error_of(&answer).0, ErrorCode::RateLimited);
}

/// A transport that hands the driver scripted events and names each peer's address.
#[derive(Default)]
pub(crate) struct Stub {
    pub(crate) events: Vec<LinkEvent>,
    sent: Vec<(PeerId, Vec<u8>)>,
    // The flow tests run real requests from peer 2 against a deterministic service.
    online: Option<Box<Sim>>,
    hold_after: Option<usize>,
    /// Run a host request after the nth send, before the client receives the batch.
    host_request: Option<(usize, ClientBody)>,
    max_sends: Option<usize>,
}
impl MessageEndpoint for Stub {
    fn transport(&self) -> TransportKind {
        TransportKind::Tcp
    }
    fn security(&self) -> TransportSecurity {
        TransportSecurity::MutualTls13
    }
    fn connected_peers(&self) -> Vec<PeerId> {
        Vec::new()
    }
    fn max_payload(&self, _: PeerId, _: Delivery) -> Option<usize> {
        None
    }
    fn send(
        &mut self,
        peer: PeerId,
        _: Lane,
        _: Delivery,
        payload: &[u8],
    ) -> engine_network::Result<()> {
        if self.max_sends.is_some_and(|max| self.sent.len() >= max) {
            return Err(engine_network::Error::QueueFull);
        }
        self.sent.push((peer, payload.to_vec()));
        if let Some(sim) = &mut self.online {
            sim.service.on_message(2, payload, sim.now);
            if let Some((_, body)) = self.host_request.take_if(|(n, _)| *n == self.sent.len()) {
                let request = ClientEnvelope {
                    v: PROTOCOL_VERSION,
                    id: 1,
                    body,
                };
                let payload = request.encode(&OnlineLimits::default()).unwrap();
                sim.service.on_message(1, &payload, sim.now);
            }
            for action in sim.service.drain_actions() {
                match action {
                    Action::Send { peer: 2, payload } => self.events.push(LinkEvent::Message {
                        peer,
                        lane: Lane::SESSION,
                        delivery: Delivery::ReliableOrdered,
                        payload,
                    }),
                    Action::Disconnect { peer: 2, reason } => {
                        self.events.push(LinkEvent::Disconnected {
                            peer,
                            reason: reason.into(),
                        })
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }
    fn poll(&mut self, _: PollBudget) -> engine_network::Result<Vec<LinkEvent>> {
        if self.hold_after.is_some_and(|n| self.sent.len() >= n) {
            return Ok(Vec::new());
        }
        Ok(std::mem::take(&mut self.events))
    }
    fn stats(&self, _: PeerId) -> Option<LinkStats> {
        None
    }
    fn peer_address(&self, peer: PeerId) -> Option<SocketAddr> {
        let last = if peer == 2 { 2 } else { 1 };
        Some(SocketAddr::from(([10, 0, 0, last], 4000)))
    }
    fn disconnect(&mut self, _: PeerId) -> bool {
        true
    }
}

#[test]
fn the_driver_limits_sign_in_by_the_address_its_transport_reports() {
    let dir = Dir::new("driver-rate");
    let policy = SignInPolicy {
        anonymous: true,
        attempts_per_address: 1,
        ..SignInPolicy::default()
    };
    let accounts = Accounts::open(
        policy,
        Some(dir.file("identities.json")),
        SanctionStore::open(dir.file("sanctions.json")).unwrap(),
    )
    .unwrap();
    let service = plain_service(&key(), ServiceConfig::default()).with_accounts(accounts);
    let binding = CertificateBinding::new(8, std::time::Duration::from_secs(30));
    let authorize = binding.authorize_verified();
    let mut server = OnlineServer::new(Stub::default(), service, binding);
    let now = Now {
        mono_ms: 1_000,
        unix_secs: UNIX,
    };
    let mut sign_in = |peer: PeerId| {
        let cert = engine_network::CertificateDer::from(peer.to_be_bytes().to_vec());
        assert!(authorize(peer, &[cert]));
        let envelope = ClientEnvelope {
            v: PROTOCOL_VERSION,
            id: 1,
            body: ClientBody::SignIn {
                credential: guest(1),
            },
        };
        server.endpoint_mut().events = vec![
            LinkEvent::Connected(peer),
            LinkEvent::Message {
                peer,
                lane: Lane::SESSION,
                delivery: Delivery::ReliableOrdered,
                payload: envelope.encode(&OnlineLimits::default()).unwrap(),
            },
        ];
        server.poll_at(now).unwrap();
        let (_, payload) = std::mem::take(&mut server.endpoint_mut().sent)
            .into_iter()
            .find(|(to, _)| *to == peer)
            .expect("an answer");
        ServerEnvelope::decode(&payload, &OnlineLimits::default())
            .unwrap()
            .body
    };
    // Two addresses have an allowance each; the third peer shares the first one's.
    assert!(matches!(sign_in(1), ServerBody::SignedIn { .. }));
    assert!(matches!(sign_in(2), ServerBody::SignedIn { .. }));
    assert_eq!(error_of(&sign_in(3)).0, ErrorCode::RateLimited);
}
