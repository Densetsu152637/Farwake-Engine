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
    let unrelated = dir.file(&format!("identities.json.{}.tmp", std::process::id()));
    fs::write(&unrelated, b"untouched").unwrap();
    let count = || fs::read_dir(path.parent().unwrap()).unwrap().count();
    let before = count();
    let failed = sim.request(1, request.clone());
    assert_eq!(count(), before);
    assert_eq!(fs::read(&unrelated).unwrap(), b"untouched");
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

#[test]
fn a_directory_without_deletion_support_keeps_the_identity() {
    struct ReadOnly;
    impl PlayerDirectory for ReadOnly {
        fn rating(&self, _: &str) -> Option<i32> {
            Some(1200)
        }
        fn is_banned(&self, _: &str) -> bool {
            false
        }
    }
    let dir = Dir::new("read-only");
    let mut sim = Sim::open(&key(), &dir, guests());
    sim.service = sim.service.with_directory(Box::new(ReadOnly));
    let subject = sim.login(1, guest(1));
    let answer = sim.request(
        1,
        ClientBody::DeleteAccount {
            subject: subject.clone(),
            credential: guest(1),
        },
    );
    assert_eq!(error_of(&answer).0, ErrorCode::Unsupported);
    assert!(sim.service.accounts().unwrap().contains(&subject));
    assert!(!sim.disconnected.contains(&1));
}

#[test]
fn a_full_address_table_preserves_live_sign_in_windows() {
    let policy = SignInPolicy {
        attempts_per_address: 1,
        ..guests()
    };
    let mut accounts = Accounts::open(policy, None, SanctionStore::in_memory()).unwrap();
    let address = |index: u16| {
        Some(std::net::IpAddr::from([
            10,
            0,
            (index >> 8) as u8,
            index as u8,
        ]))
    };
    for index in 0..4096 {
        assert!(accounts.allow_attempt(address(index), 0));
    }
    assert!(!accounts.allow_attempt(address(4096), 59_999));
    assert!(!accounts.allow_attempt(address(0), 59_999));
    assert!(accounts.allow_attempt(address(4096), 60_000));
    assert!(accounts.allow_attempt(address(0), 60_000));
}

#[test]
fn empty_sanctions_files_are_invalid_and_a_failed_refresh_preserves_bans() {
    let dir = Dir::new("empty-sanctions");
    let path = dir.file("sanctions.json");
    let mut empty = SanctionStore::open(&path).unwrap();
    fs::write(&path, []).unwrap();
    assert_eq!(
        empty.refresh().unwrap_err().kind(),
        std::io::ErrorKind::InvalidData
    );
    assert!(
        matches!(SanctionStore::open(&path), Err(error) if error.kind() == std::io::ErrorKind::InvalidData)
    );
    fs::remove_file(&path).unwrap();
    sanction(&dir, "player", SanctionKind::Ban, None);
    let mut banned = SanctionStore::open(&path).unwrap();
    fs::write(&path, []).unwrap();
    assert_eq!(
        banned.refresh().unwrap_err().kind(),
        std::io::ErrorKind::InvalidData
    );
    assert!(banned.active("player", SanctionKind::Ban, UNIX).is_some());
}

#[test]
fn embedded_stores_refuse_aliased_destinations_before_writing() {
    let dir = Dir::new("embedded-stores");
    let identity = dir.file("players.json");
    let sanctions = dir.file("sanctions.json");
    let open = |path| {
        Accounts::open(
            guests(),
            Some(identity.clone()),
            SanctionStore::open(path).unwrap(),
        )
    };
    for alias in [
        identity.clone(),
        dir.file("./players.json"),
        dir.file("PLAYERS.json"),
    ] {
        assert!(
            matches!(open(alias), Err(error) if error.kind() == std::io::ErrorKind::InvalidInput)
        );
        assert!(!identity.exists());
    }
    let mut accounts = open(sanctions.clone()).unwrap();
    let guest = accounts.prove_guest(&[1; DEVICE_SECRET_BYTES]).unwrap();
    accounts.admit(&guest, UNIX, &BTreeSet::new()).unwrap();
    accounts.save().unwrap();
    drop(accounts);
    assert!(open(sanctions).unwrap().contains(&guest.subject));
    let same = dir.file("same.json");
    let store = SanctionStore::open(&same).unwrap();
    fs::hard_link(&identity, &same).unwrap();
    assert!(matches!(Accounts::open(guests(), Some(identity), store),
        Err(error) if error.kind() == std::io::ErrorKind::InvalidInput));
}

#[test]
fn duplicate_provider_names_are_refused_by_the_policy() {
    let policy = SignInPolicy {
        providers: vec![custom(), custom()],
        ..guests()
    };
    assert!(matches!(
        Accounts::open(policy, None, SanctionStore::in_memory()),
        Err(error) if error.kind() == std::io::ErrorKind::InvalidInput
    ));
}

#[test]
fn a_transport_batch_uses_one_sanction_snapshot_and_bounds_durable_deletions() {
    let dir = Dir::new("batch");
    let mut sim = Sim::open(&key(), &dir, guests());
    fs::write(dir.file("sanctions.json"), b"invalid").unwrap();
    sim.service.begin_poll();
    let first = sim.login(1, guest(1));
    let second = sim.login(2, guest(2));
    sim.service.tick(sim.now);
    assert_eq!(sim.service.stats().store_failures, 1);
    let delete = |subject: &str, who| ClientBody::DeleteAccount {
        subject: subject.into(),
        credential: guest(who),
    };
    assert!(matches!(
        sim.request(1, delete(&first, 1)),
        ServerBody::AccountDeleted { .. }
    ));
    assert_eq!(
        error_of(&sim.request(2, delete(&second, 2))).0,
        ErrorCode::RateLimited
    );
    assert!(sim.service.accounts().unwrap().contains(&second));
    sim.service.end_poll();
    fs::write(dir.file("sanctions.json"), br#"{"sanctions":[]}"#).unwrap();
    sim.service.begin_poll();
    assert!(matches!(
        sim.request(2, delete(&second, 2)),
        ServerBody::AccountDeleted { .. }
    ));
    sim.login(3, guest(3));
    sim.service.end_poll();
    assert_eq!(sim.service.stats().store_failures, 1);
}
