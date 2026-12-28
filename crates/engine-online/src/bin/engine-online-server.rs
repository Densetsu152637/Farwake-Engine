//! Reference online-services server: admission gate + lobby + matchmaking over mutual-TLS QUIC
//! (or TLS-over-TCP). Self-hostable; contacts no external service.
//!
//! ```text
//! engine-online-server run --config server.json [--exit-on-stdin-close]
//! engine-online-server generate-key --out signing.pem --key-id k1 --issuer my-studio
//! engine-online-server issue-token --config server.json --client-cert client.pem --subject alice [--ttl 3600]
//! engine-online-server ban --config server.json --subject guest-1f.. --reason "cheating" [--duration 86400]
//! engine-online-server restrict --config server.json --subject guest-1f.. --reason "griefing" [--duration 86400]
//! engine-online-server lift --config server.json --subject guest-1f.. [--kind ban|restrict]
//! engine-online-server sanctions --config server.json
//! ```
//!
//! Secrets are read from the files named in the config and are never printed. `run` prints one
//! line (`engine-online-server listening <addr> transport=<quic|tcp> key_id=<id>`) once bound.
use engine_online::config::{
    ServerFileConfig, TransportChoice, build_server, encode_public_key, generate_signing_key,
    issue_connect_token,
};
use engine_online::service::{Sanction, SanctionKind, SanctionStore};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const USAGE: &str = "usage:\n  engine-online-server run --config <file> [--exit-on-stdin-close]\n  engine-online-server generate-key --out <file> --key-id <id> --issuer <name>\n  engine-online-server issue-token --config <file> --client-cert <file> --subject <name> [--ttl <secs>]\n  engine-online-server ban|restrict --config <file> --subject <name> --reason <text> [--duration <secs>]\n  engine-online-server lift --config <file> --subject <name> [--kind ban|restrict]\n  engine-online-server sanctions --config <file>";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args, &mut std::io::stdout()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("engine-online-server: {message}");
            ExitCode::FAILURE
        }
    }
}

/// Value of `--name <value>` (each flag at most once).
fn flag(args: &[String], name: &str) -> Result<Option<String>, String> {
    let mut found = None;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == name {
            if found.is_some() {
                return Err(format!("{name} given twice"));
            }
            found = Some(
                iter.next()
                    .ok_or_else(|| format!("{name} needs a value"))?
                    .clone(),
            );
        }
    }
    Ok(found)
}
fn required(args: &[String], name: &str) -> Result<String, String> {
    flag(args, name)?.ok_or_else(|| format!("missing {name}\n{USAGE}"))
}
fn reject_unknown(args: &[String], allowed: &[&str], switches: &[&str]) -> Result<(), String> {
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if allowed.contains(&arg.as_str()) {
            iter.next();
        } else if !switches.contains(&arg.as_str()) {
            return Err(format!("unexpected argument {arg:?}\n{USAGE}"));
        }
    }
    Ok(())
}

fn run(args: &[String], out: &mut dyn Write) -> Result<(), String> {
    let Some((command, rest)) = args.split_first() else {
        return Err(USAGE.into());
    };
    match command.as_str() {
        "run" => {
            reject_unknown(rest, &["--config"], &["--exit-on-stdin-close"])?;
            serve(
                &PathBuf::from(required(rest, "--config")?),
                rest.iter().any(|a| a == "--exit-on-stdin-close"),
            )
        }
        "generate-key" => {
            reject_unknown(rest, &["--out", "--key-id", "--issuer"], &[])?;
            let public = generate_signing_key(
                &PathBuf::from(required(rest, "--out")?),
                &required(rest, "--key-id")?,
                &required(rest, "--issuer")?,
            )
            .map_err(|e| e.to_string())?;
            // Only the public half is printed; the private key lives in the file.
            println!(
                "key_id={} public_key={}",
                public.key_id(),
                encode_public_key(&public)
            );
            Ok(())
        }
        "issue-token" => {
            reject_unknown(
                rest,
                &["--config", "--client-cert", "--subject", "--ttl"],
                &[],
            )?;
            let config = ServerFileConfig::load(&PathBuf::from(required(rest, "--config")?))
                .map_err(|e| e.to_string())?;
            let ttl = match flag(rest, "--ttl")? {
                Some(text) => text.parse::<u64>().map_err(|_| "--ttl must be seconds")?,
                None => 3600,
            };
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| "system clock is before 1970")?
                .as_secs();
            let token = issue_connect_token(
                &config,
                &PathBuf::from(required(rest, "--client-cert")?),
                &required(rest, "--subject")?,
                ttl,
                now,
            )
            .map_err(|e| e.to_string())?;
            println!("{token}");
            Ok(())
        }
        "ban" => sanction(rest, SanctionKind::Ban),
        "restrict" => sanction(rest, SanctionKind::Restrict),
        "lift" => lift(rest, out),
        "sanctions" => list_sanctions(rest, out),
        _ => Err(format!("unknown command {command:?}\n{USAGE}")),
    }
}

fn lift(args: &[String], out: &mut dyn Write) -> Result<(), String> {
    reject_unknown(args, &["--config", "--subject", "--kind"], &[])?;
    let kind = match flag(args, "--kind")?.as_deref() {
        None => None,
        Some("ban") => Some(SanctionKind::Ban),
        Some("restrict") => Some(SanctionKind::Restrict),
        Some(_) => return Err("--kind must be ban or restrict".into()),
    };
    let subject = required(args, "--subject")?;
    let lifted = sanction_store(args)?
        .lift(&subject, kind)
        .map_err(|e| e.to_string())?;
    writeln!(out, "lifted {lifted}").map_err(|e| e.to_string())
}

fn list_sanctions(args: &[String], out: &mut dyn Write) -> Result<(), String> {
    reject_unknown(args, &["--config"], &[])?;
    let store = sanction_store(args)?;
    for s in store.list(unix_now()?) {
        let kind = match s.kind {
            SanctionKind::Ban => "ban",
            SanctionKind::Restrict => "restrict",
        };
        let until = s.until.map_or_else(|| "never".into(), |u| u.to_string());
        writeln!(
            out,
            "{kind} {} until={until} reason={:?}",
            s.subject, s.reason
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn unix_now() -> Result<u64, String> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "system clock is before 1970")?
        .as_secs())
}

fn sanction_store(args: &[String]) -> Result<SanctionStore, String> {
    let config = ServerFileConfig::load(&PathBuf::from(required(args, "--config")?))
        .map_err(|e| e.to_string())?;
    let identity = config
        .identity
        .ok_or("the config has no identity section")?;
    SanctionStore::open(identity.sanctions_file).map_err(|e| e.to_string())
}

/// Operators only: whoever can run this can already write the sanctions file.
fn sanction(args: &[String], kind: SanctionKind) -> Result<(), String> {
    reject_unknown(
        args,
        &["--config", "--subject", "--reason", "--duration"],
        &[],
    )?;
    let created = unix_now()?;
    let until = match flag(args, "--duration")? {
        Some(text) => Some(
            created.saturating_add(
                text.parse::<u64>()
                    .map_err(|_| "--duration must be seconds")?,
            ),
        ),
        None => None,
    };
    sanction_store(args)?
        .set(Sanction {
            subject: required(args, "--subject")?,
            kind,
            reason: required(args, "--reason")?,
            created,
            until,
        })
        .map_err(|e| e.to_string())
}

fn serve(config_path: &Path, exit_on_stdin_close: bool) -> Result<(), String> {
    let config = ServerFileConfig::load(config_path).map_err(|e| e.to_string())?;
    let mut built = build_server(&config).map_err(|e| e.to_string())?;
    let transport = match config.transport {
        TransportChoice::Quic => "quic",
        TransportChoice::Tcp => "tcp",
    };
    println!(
        "engine-online-server listening {} transport={transport} key_id={}",
        built.local_addr,
        built.public_key.key_id()
    );
    std::io::stdout().flush().map_err(|e| e.to_string())?;

    let stop = Arc::new(AtomicBool::new(false));
    if exit_on_stdin_close {
        // Opt-in: supervisors that start the process with a closed stdin must not use this.
        let stop = stop.clone();
        thread::spawn(move || {
            let mut sink = [0u8; 256];
            let mut stdin = std::io::stdin();
            while matches!(stdin.read(&mut sink), Ok(n) if n > 0) {}
            stop.store(true, Ordering::SeqCst);
        });
    }
    while !stop.load(Ordering::SeqCst) {
        let handled = built.server.poll().map_err(|e| e.to_string())?;
        if handled == 0 {
            thread::sleep(Duration::from_millis(2));
        }
    }
    built.server.shutdown();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(line: &[&str]) -> Result<String, String> {
        let args: Vec<String> = line.iter().map(|s| (*s).to_owned()).collect();
        let mut out = Vec::new();
        run(&args, &mut out)?;
        String::from_utf8(out).map_err(|e| e.to_string())
    }

    #[test]
    fn the_admin_commands_ban_restrict_list_and_lift() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "farwake-online-admin-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("server.json");
        std::fs::write(
            &config,
            r#"{
                "tls": {"server_chain": "c.pem", "server_key": "k.pem", "client_roots": "r.pem"},
                "tokens": {"signing_key": "s.pem", "key_id": "k1", "issuer": "dev"},
                "identity": {"identity_file": "identities.json", "sanctions_file": "sanctions.json"}
            }"#,
        )
        .unwrap();
        let config = config.to_str().unwrap();
        let with = |rest: &[&str]| {
            let mut line = vec![rest[0], "--config", config];
            line.extend_from_slice(&rest[1..]);
            command(&line)
        };
        with(&["ban", "--subject", "guest-a", "--reason", "cheating"]).unwrap();
        with(&[
            "restrict",
            "--subject",
            "guest-b",
            "--reason",
            "spam",
            "--duration",
            "600",
        ])
        .unwrap();
        let listed = with(&["sanctions"]).unwrap();
        assert!(
            listed.contains("ban guest-a until=never reason=\"cheating\""),
            "{listed}"
        );
        assert!(listed.contains("restrict guest-b until="), "{listed}");
        assert_eq!(
            with(&["lift", "--subject", "guest-a", "--kind", "ban"]).unwrap(),
            "lifted 1\n"
        );
        assert!(!with(&["sanctions"]).unwrap().contains("guest-a"));
        assert!(
            with(&["ban", "--subject", "guest-a"]).is_err(),
            "a reason is required"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
