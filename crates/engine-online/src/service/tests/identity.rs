//! Account lifecycle at the service boundary, with synthetic credentials and a manual clock.
use super::*;
use std::fs;

fn studio_credential() -> Credential {
    let claims = claims("studio-backend", "game", "alice", UNIX + 3600);
    Credential::Provider {
        provider: "studio".into(),
        token: Blob(hs256(SECRET, &claims).into_bytes()),
    }
}

#[test]
fn failed_deletion_keeps_the_account_and_player_data_for_a_retry() {
    let dir = Dir::new("delete-retry");
    let key = key();
    let mut sim = Sim::open(&key, &dir, guests());
    let directory = SharedDirectory(Arc::new(Mutex::new(InMemoryDirectory::new(4))));
    sim.service = sim.service.with_directory(Box::new(directory.clone()));
    let subject = sim.login(1, guest(1));
    assert!(directory.0.lock().unwrap().set_rating(&subject, 1200));
    sim.service.accounts_mut().unwrap().save().unwrap();
    let request = ClientBody::DeleteAccount {
        subject: subject.clone(),
        credential: guest(1),
    };

    // A directory in place of the destination makes replacement fail even under an admin account.
    let path = dir.file("identities.json");
    let saved = dir.file("before.json");
    fs::rename(&path, &saved).unwrap();
    fs::create_dir(&path).unwrap();
    let failed = sim.request(1, request.clone());
    fs::remove_dir(&path).unwrap();
    fs::rename(&saved, &path).unwrap();
    assert_eq!(error_of(&failed).0, ErrorCode::Internal);
    assert!(sim.service.accounts().unwrap().contains(&subject));
    assert_eq!(directory.rating(&subject), Some(1200));
    assert!(!sim.disconnected.contains(&1));

    assert_eq!(
        sim.request(1, request),
        ServerBody::AccountDeleted {
            subject: subject.clone()
        }
    );
    assert_eq!(directory.rating(&subject), None);
    assert!(sim.disconnected.contains(&1));
    drop(sim);
    let restarted = Sim::open(&key, &dir, guests());
    assert!(!restarted.service.accounts().unwrap().contains(&subject));
}

#[test]
fn provider_deletion_preserves_the_join_code_window_until_expiry() {
    let mut cfg = ServiceConfig::default();
    cfg.limits.join_code_failures_per_peer = 2;
    let window_ms = cfg.limits.join_code_window_ms;
    let policy = SignInPolicy {
        providers: vec![custom()],
        ..guests()
    };
    let accounts = Accounts::open(policy, None, SanctionStore::in_memory()).unwrap();
    let mut sim = Sim::with_service(plain_service(&key(), cfg).with_accounts(accounts));
    let subject = sim.login(1, studio_credential());
    let by_code = |code: &str| ClientBody::JoinSession {
        target: JoinTarget::Code { code: code.into() },
        candidates: None,
    };
    // No sessions exist yet.
    for _ in 0..2 {
        assert_eq!(
            error_of(&sim.request(1, by_code("AAAAAAAAAAAAAAAA"))).0,
            ErrorCode::NotFound
        );
    }
    let deleted = sim.request(
        1,
        ClientBody::DeleteAccount {
            subject: subject.clone(),
            credential: studio_credential(),
        },
    );
    assert!(matches!(deleted, ServerBody::AccountDeleted { .. }));
    assert_eq!(sim.login(2, studio_credential()), subject);
    sim.login(3, guest(3));
    let code = created(sim.request(3, room(true))).code.unwrap();
    sim.now.mono_ms += window_ms - 1;
    assert_eq!(
        error_of(&sim.request(2, by_code(&code))).0,
        ErrorCode::RateLimited
    );
    assert_eq!(sim.service.tracked_code_guessers(), 1);
    sim.now.mono_ms += 1;
    assert!(matches!(
        sim.request(2, by_code(&code)),
        ServerBody::Joined { .. }
    ));
}

#[test]
fn only_unused_guests_release_capacity_at_token_expiry_across_restart() {
    let dir = Dir::new("pending-guests");
    let key = key();
    let policy = || SignInPolicy {
        providers: vec![custom()],
        max_identities: 3,
        guest_idle_expiry_secs: 1000,
        token_ttl_secs: 120,
        ..guests()
    };
    let mut sim = Sim::open(&key, &dir, policy());
    let established = sim.login(1, guest(1));
    sim.service.on_disconnected(1, sim.now);
    let ServerBody::SignedIn {
        subject: pending, ..
    } = sim.sign_in(2, guest(2))
    else {
        panic!("guest sign-in failed");
    };
    let ServerBody::SignedIn {
        subject: provider, ..
    } = sim.sign_in(3, studio_credential())
    else {
        panic!("provider sign-in failed");
    };
    sanction(&dir, &pending, SanctionKind::Ban, None);
    drop(sim);

    let mut sim = Sim::open(&key, &dir, policy());
    sim.now.unix_secs += 119;
    assert_eq!(
        error_of(&sim.sign_in(4, guest(4))).0,
        ErrorCode::LimitExceeded
    );
    sim.now.unix_secs += 1;
    let answer = sim.sign_in(5, guest(4));
    assert!(matches!(answer, ServerBody::SignedIn { .. }), "{answer:?}");
    let accounts = sim.service.accounts().unwrap();
    assert_eq!(accounts.len(), 3);
    assert!(accounts.contains(&established));
    assert!(accounts.contains(&provider));
    assert!(!accounts.contains(&pending));
    assert_eq!(error_of(&sim.sign_in(6, guest(2))).0, ErrorCode::Forbidden);
}

#[test]
fn a_refused_hello_does_not_extend_guest_retention_on_tick() {
    let dir = Dir::new("refused-hello");
    let policy = SignInPolicy {
        token_ttl_secs: 60,
        ..guests()
    };
    let mut sim = Sim::open(&key(), &dir, policy);
    let ServerBody::SignedIn { subject, token, .. } = sim.sign_in(1, guest(1)) else {
        panic!("guest sign-in failed");
    };
    let mut directory = InMemoryDirectory::new(4);
    assert!(directory.ban(&subject));
    sim.service = sim.service.with_directory(Box::new(directory));
    let refused = sim.request(1, ClientBody::Hello { token });
    assert_eq!(error_of(&refused).0, ErrorCode::Forbidden);
    sim.now.unix_secs += 60;
    sim.now.mono_ms += 60_000;
    sim.service.tick(sim.now);
    assert!(sim.service.accounts().unwrap().is_empty());
}
