//! Load provider configuration and exercise the keys without opening a listener.
use super::*;
use crate::{
    test_dir::Dir,
    token::provider::testing::{Es256Issuer, SECRET, claims, hs256},
};
use std::{fs, io::Write};

fn configured_accounts(
    dir: &Dir,
    file_bytes: &[u8],
    es: &Es256Issuer,
) -> Result<Accounts, OnlineError> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(dir.file("shared.key"))
        .unwrap()
        .write_all(file_bytes)
        .unwrap();
    let (kid, ProviderKey::Es256(point)) = es.key() else {
        panic!("expected a test ES256 key");
    };
    let config = serde_json::json!({
        "tls": {"server_chain": "chain.pem", "server_key": "key.pem", "client_roots": "roots.pem"},
        "tokens": {"signing_key": "sign.pem", "key_id": "k1", "issuer": "dev"},
        "identity": {
            "identity_file": "identities.json",
            "sanctions_file": "sanctions.json",
            "providers": [
                {
                    "name": "studio", "kind": "custom", "issuer": "studio-backend", "audience": "game",
                    "keys": [{"alg": "HS256", "secret_file": "shared.key"}]
                },
                {
                    "name": "oidc", "kind": "openid", "issuer": "https://issuer.test", "audience": "game",
                    "keys": [{
                        "alg": "ES256", "kid": kid, "x": URL_SAFE_NO_PAD.encode(&point[1..33]),
                        "y": URL_SAFE_NO_PAD.encode(&point[33..])
                    }]
                }
            ]
        }
    });
    let path = dir.file("server.json");
    fs::write(&path, config.to_string()).unwrap();
    let config = ServerFileConfig::load(&path).unwrap();
    open_accounts(config.identity.as_ref().unwrap())
}

#[test]
fn config_loads_both_providers_and_preserves_a_minimum_binary_secret() {
    let dir = Dir::new("config-providers");
    let es = Es256Issuer::new();
    let mut secret = [0x81; 32];
    secret[30..].copy_from_slice(b"\t ");
    let accounts = configured_accounts(&dir, &secret, &es).unwrap();
    let custom = hs256(&secret, &claims("studio-backend", "game", "alice", 500));
    let oidc = es.sign(&claims("https://issuer.test", "game", "alice", 500));
    let a = accounts
        .prove_provider("studio", custom.as_bytes(), 400)
        .unwrap();
    let b = accounts
        .prove_provider("oidc", oidc.as_bytes(), 400)
        .unwrap();
    assert_ne!(a.subject, b.subject);
    assert!(dir.file("identities.json").is_file());
}

#[test]
fn hs256_removes_only_one_lf_or_crlf_and_checks_the_remaining_length() {
    let es = Es256Issuer::new();
    let claims = claims("studio-backend", "game", "alice", 500);
    let secret = [SECRET, b"\n"].concat();
    let token = hs256(&secret, &claims);
    for ending in [b"\n".as_slice(), b"\r\n"] {
        let dir = Dir::new("config-ending");
        let bytes = [secret.as_slice(), ending].concat();
        let accounts = configured_accounts(&dir, &bytes, &es).unwrap();
        accounts
            .prove_provider("studio", token.as_bytes(), 400)
            .unwrap();
        let trimmed = hs256(SECRET, &claims);
        assert!(
            accounts
                .prove_provider("studio", trimmed.as_bytes(), 400)
                .is_err()
        );
    }
    let dir = Dir::new("config-short");
    let too_short = [&SECRET[..31], b"\r\n"].concat();
    assert!(matches!(
        configured_accounts(&dir, &too_short, &es),
        Err(OnlineError::Config(_))
    ));
}

#[test]
fn config_rejects_store_aliases_and_duplicate_providers_before_opening() {
    let dir = Dir::new("config-overlap");
    let mut config = serde_json::json!({
        "tls": {"server_chain": "chain.pem", "server_key": "key.pem", "client_roots": "roots.pem"},
        "tokens": {"signing_key": "sign.pem", "key_id": "k1", "issuer": "dev"},
        "identity": {"identity_file": "db.json", "sanctions_file": "./db.json"}
    });
    let path = dir.file("config.json");
    let load = |config: &serde_json::Value| {
        fs::write(&path, config.to_string()).unwrap();
        ServerFileConfig::load(&path)
    };
    assert!(matches!(load(&config), Err(OnlineError::Config(message)) if
        message.contains("identity_file") && message.contains("sanctions_file")));
    assert!(!dir.file("db.json").exists());
    fs::write(dir.file("db.json"), b"{}").unwrap();
    fs::hard_link(dir.file("db.json"), dir.file("alias.json")).unwrap();
    config["identity"]["sanctions_file"] = "alias.json".into();
    assert!(matches!(load(&config), Err(OnlineError::Config(_))));
    config["identity"]["sanctions_file"] = "different.json".into();
    let provider = serde_json::json!({
        "name": "repeated", "kind": "custom", "issuer": "studio", "audience": "game",
        "keys": [{"alg": "HS256", "secret_file": "unused.key"}]
    });
    config["identity"]["providers"] = serde_json::json!([provider, provider]);
    assert!(
        matches!(load(&config), Err(OnlineError::Config(message)) if message.contains("provider"))
    );
}
