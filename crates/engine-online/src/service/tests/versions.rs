//! Versioned traffic from a token-only client sharing a session with a current client.
use super::*;

fn send(sim: &mut Sim, version: u16, body: ClientBody) -> Vec<ServerEnvelope> {
    let limits = OnlineLimits::default();
    let payload = ClientEnvelope {
        v: version,
        id: 17,
        body,
    }
    .encode(&limits)
    .unwrap();
    sim.service.on_message(2, &payload, sim.now);
    sim.service
        .drain_actions()
        .into_iter()
        .filter_map(|action| match action {
            Action::Send { peer: 2, payload } => {
                Some(ServerEnvelope::decode(&payload, &limits).unwrap())
            }
            Action::Disconnect { peer, .. } => {
                sim.disconnected.push(peer);
                None
            }
            _ => None,
        })
        .collect()
}

fn legacy_peer(sim: &mut Sim) {
    sim.connect(2);
    let token = sim
        .service
        .issuer
        .issue(
            &crate::token::TokenRequest {
                audience: "engine-online",
                subject: "legacy",
                session: None,
                cert_sha256: crate::token::fingerprint(&2u64.to_be_bytes()),
                lifetime_secs: 600,
                scopes: vec![Scope::Connect],
            },
            UNIX,
        )
        .unwrap();
    let hello = send(sim, 1, ClientBody::Hello { token: Blob(token) });
    assert!(matches!(&hello[..], [ServerEnvelope {
        v: 1, id: 17, body: ServerBody::HelloOk { subject, .. }
    }] if subject == "legacy"));
}

#[test]
fn exhausted_peers_still_cannot_switch_or_use_an_unknown_protocol() {
    for version in [2, 3] {
        let mut cfg = ServiceConfig::default();
        cfg.limits.request_burst = 1;
        cfg.limits.requests_per_second = 1;
        let mut sim = Sim::with_service(plain_service(&key(), cfg));
        legacy_peer(&mut sim);
        let list = || ClientBody::ListSessions {
            filter: Default::default(),
            after: None,
            limit: 1,
        };
        let served = send(&mut sim, 1, list());
        assert!(matches!(
            &served[..],
            [ServerEnvelope {
                v: 1,
                id: 17,
                body: ServerBody::SessionList { .. }
            }]
        ));
        let limited = send(&mut sim, 1, list());
        assert!(matches!(
            &limited[..],
            [ServerEnvelope {
                v: 1,
                id: 17,
                body: ServerBody::Error {
                    code: ErrorCode::RateLimited,
                    ..
                }
            }]
        ));
        assert!(!sim.disconnected.contains(&2));
        let denied = send(&mut sim, version, list());
        assert!(matches!(
            &denied[..],
            [ServerEnvelope {
                v: 1,
                id: 17,
                body: ServerBody::Error {
                    code: ErrorCode::Unsupported,
                    ..
                }
            }]
        ));
        assert!(sim.disconnected.contains(&2));
    }
}

#[test]
fn legacy_peers_never_receive_new_session_notifications() {
    let mut cfg = ServiceConfig::default();
    cfg.limits.chat_enabled = true;
    let accounts = Accounts::open(guests(), None, SanctionStore::in_memory()).unwrap();
    let mut sim = Sim::with_service(plain_service(&key(), cfg).with_accounts(accounts));
    let host = sim.login(1, guest(1));
    let id = created(sim.request(1, room(false))).id;
    let set = || ClientBody::SetMemberAttributes {
        session_id: id,
        player: host.clone(),
        attributes: BTreeMap::from([("role".into(), "scout".into())]),
    };
    assert_eq!(sim.request(1, set()), ServerBody::Ack {});
    legacy_peer(&mut sim);
    let joined = send(&mut sim, 1, join(id));
    assert!(
        joined
            .iter()
            .any(|reply| reply.v == 1 && matches!(reply.body, ServerBody::Joined { .. }))
    );
    assert!(
        joined
            .iter()
            .all(|reply| !matches!(reply.body, ServerBody::MemberAttributes { .. }))
    );
    assert_eq!(sim.request(1, set()), ServerBody::Ack {});
    let chat = say(ChatTarget::Lobby { session_id: id }, "ready");
    assert_eq!(sim.request(1, chat), ServerBody::Ack {});
    assert!(sim.notifications(2).is_empty());
    let reply = send(
        &mut sim,
        1,
        ClientBody::SetReady {
            session_id: id,
            ready: true,
        },
    );
    assert!(
        reply
            .iter()
            .any(|item| item.v == 1 && matches!(item.body, ServerBody::Ack {}))
    );
    assert!(!sim.disconnected.contains(&2));
}

#[test]
fn legacy_expired_codes_use_a_known_error_and_a_version_switch_is_denied() {
    let mut cfg = ServiceConfig::default();
    cfg.limits.join_code_ttl_ms = 1000;
    let accounts = Accounts::open(guests(), None, SanctionStore::in_memory()).unwrap();
    let mut sim = Sim::with_service(plain_service(&key(), cfg).with_accounts(accounts));
    sim.login(1, guest(1));
    let code = created(sim.request(1, room(true))).code.unwrap();
    legacy_peer(&mut sim);
    sim.now.mono_ms += 1000;
    let join = ClientBody::JoinSession {
        target: JoinTarget::Code { code },
        candidates: None,
    };
    let expired = send(&mut sim, 1, join);
    assert!(matches!(
        &expired[..],
        [ServerEnvelope {
            v: 1,
            id: 17,
            body: ServerBody::Error {
                code: ErrorCode::NotFound,
                ..
            }
        }]
    ));
    let switched = send(&mut sim, 2, room(false));
    assert!(matches!(
        &switched[..],
        [ServerEnvelope {
            v: 1,
            id: 17,
            body: ServerBody::Error {
                code: ErrorCode::Unsupported,
                ..
            }
        }]
    ));
    assert!(sim.disconnected.contains(&2));
}

#[test]
fn legacy_sign_in_is_rejected_before_identity_creation() {
    let accounts = Accounts::open(guests(), None, SanctionStore::in_memory()).unwrap();
    let mut sim =
        Sim::with_service(plain_service(&key(), ServiceConfig::default()).with_accounts(accounts));
    sim.connect(2);
    let reply = send(
        &mut sim,
        1,
        ClientBody::SignIn {
            credential: guest(2),
        },
    );
    assert!(matches!(
        &reply[..],
        [ServerEnvelope {
            v: 1,
            id: 17,
            body: ServerBody::Error {
                code: ErrorCode::Unsupported,
                ..
            }
        }]
    ));
    assert!(sim.service.accounts().unwrap().is_empty());
}
