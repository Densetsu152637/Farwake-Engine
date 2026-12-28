//! The public blocking calls over an in-process, synchronously driven control service.
use super::*;
use crate::{
    ClientEvent, OnlineClient,
    lobby::connect::{ConnectError, JoinOptions, join_by_code, quick_join},
    protocol::SessionFilter,
};
use std::time::Duration;

fn fixture(cfg: ServiceConfig, private: bool) -> (OnlineClient<Stub>, SessionView) {
    let accounts = Accounts::open(guests(), None, SanctionStore::in_memory()).unwrap();
    let limits = cfg.limits.clone();
    let mut sim = Sim::with_service(plain_service(&key(), cfg).with_accounts(accounts));
    let host = sim.login(1, guest(1));
    sim.login(2, guest(2));
    let session = created(sim.request(1, room(private)));
    if limits.request_burst > 1 {
        let attributes = ClientBody::SetMemberAttributes {
            session_id: session.id,
            player: host,
            attributes: BTreeMap::from([("colour".into(), "blue".into())]),
        };
        assert_eq!(sim.request(1, attributes), ServerBody::Ack {});
    }
    let endpoint = Stub {
        online: Some(Box::new(sim)),
        ..Stub::default()
    };
    (OnlineClient::new(endpoint, limits).unwrap(), session)
}

fn member(client: &OnlineClient<Stub>, session: SessionId) -> bool {
    client
        .endpoint()
        .online
        .as_ref()
        .unwrap()
        .service
        .lobby()
        .is_member(2, session)
}

fn by_code(client: &mut OnlineClient<Stub>, session: &SessionView) -> ConnectError {
    join_by_code(
        client,
        JoinOptions {
            code: session.code.as_deref().unwrap(),
            relays: &[],
            latencies: &BTreeMap::new(),
            quic: Default::default(),
            timeout: Duration::ZERO,
        },
        |_| None,
        &mut || {},
    )
    .err()
    .expect("no relay was configured")
}

#[test]
fn failed_relay_setup_releases_only_the_new_membership_for_retry() {
    let (mut client, session) = fixture(ServiceConfig::default(), true);
    for _ in 0..2 {
        assert!(matches!(
            by_code(&mut client, &session),
            ConnectError::NoRelay
        ));
        assert!(!member(&client, session.id));
    }
    let request = ClientBody::JoinSession {
        target: JoinTarget::Code {
            code: session.code.clone().unwrap(),
        },
        candidates: None,
    };
    let id = client.request(request).unwrap();
    assert!(member(&client, session.id));
    assert!(matches!(
        by_code(&mut client, &session),
        ConnectError::Refused { .. }
    ));
    assert!(member(&client, session.id));
    assert!(client.poll().unwrap().iter().any(|event| matches!(
        event, ClientEvent::Response { id: reply, body: ServerBody::Joined { .. } } if *reply == id
    )));
}

#[test]
fn a_timeout_with_a_delayed_join_reply_releases_the_correct_membership() {
    let (mut client, session) = fixture(ServiceConfig::default(), true);
    client.endpoint_mut().hold_replies = true;
    assert!(matches!(
        by_code(&mut client, &session),
        ConnectError::Timeout
    ));
    assert!(!member(&client, session.id));
    client.endpoint_mut().hold_replies = false;
    assert!(matches!(
        by_code(&mut client, &session),
        ConnectError::NoRelay
    ));
    assert!(!member(&client, session.id));
}

#[test]
fn quick_join_preserves_unrelated_replies_and_bundled_member_data_once() {
    let (mut client, session) = fixture(ServiceConfig::default(), false);
    let previous = client
        .request(ClientBody::ListSessions {
            filter: SessionFilter::default(),
            after: None,
            limit: 1,
        })
        .unwrap();
    let (joined, _) = quick_join(
        &mut client,
        SessionFilter::default(),
        Duration::ZERO,
        &mut || {},
    )
    .unwrap()
    .unwrap();
    assert_eq!(joined.id, session.id);
    let pending = client.poll().unwrap();
    assert!(matches!(
        pending.first(),
        Some(ClientEvent::Response { id, body: ServerBody::SessionList { .. } }) if *id == previous
    ));
    assert!(pending.iter().any(|event| matches!(
        event, ClientEvent::Notification(ServerBody::MemberAttributes { attributes, .. })
        if attributes.get("colour").is_some_and(|colour| colour == "blue")
    )));
    assert!(client.poll().unwrap().is_empty());
}

#[test]
fn quick_join_honours_small_list_limits() {
    let mut cfg = ServiceConfig::default();
    cfg.limits.max_list_page = 1;
    let (mut client, session) = fixture(cfg, false);
    let (joined, _) = quick_join(
        &mut client,
        SessionFilter::default(),
        Duration::ZERO,
        &mut || {},
    )
    .unwrap()
    .unwrap();
    assert_eq!(joined.id, session.id);
}

#[test]
fn quick_join_returns_the_request_rate_refusal_instead_of_timing_out() {
    let mut cfg = ServiceConfig::default();
    cfg.limits.request_burst = 1;
    cfg.limits.requests_per_second = 1;
    let (mut client, session) = fixture(cfg, false);
    let result = quick_join(
        &mut client,
        SessionFilter::default(),
        Duration::ZERO,
        &mut || {},
    );
    assert!(matches!(
        result,
        Err(ConnectError::Refused {
            code: ErrorCode::RateLimited,
            ..
        })
    ));
    assert!(!member(&client, session.id));
}
