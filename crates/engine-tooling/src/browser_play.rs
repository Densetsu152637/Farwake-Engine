//! Native gameplay with a same-machine browser controller and offscreen GPU canvas.
mod game;
mod http;
mod input;
mod session;

#[cfg(test)]
pub(crate) mod launcher_tests;

use crate::runtime_entry::StopMonitor;
use anyhow::{Result, anyhow};
use engine_core::EngineApp;
use serde_json::json;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const WIDTH: u32 = 640;
const HEIGHT: u32 = 360;
type Configure = fn(&mut EngineApp) -> engine_core::Result<()>;

struct ProjectSource {
    manifest: PathBuf,
    saves: PathBuf,
    configure: Configure,
}

/// Runs the generated browser companion until End session, idle expiry or host shutdown.
/// The caller supplies the game's native registration hook. Returns the process exit code.
pub fn run(configure: Configure) -> i32 {
    let _log = engine_log::init(engine_log::LogConfig::new())
        .inspect_err(|error| eprintln!("warning: logging disabled: {error}"))
        .ok();
    let mut ready = false;
    match execute(configure, &mut ready) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("Browser Play: {error:#}");
            if !ready {
                let result = json!({"diagnostics":[{"code":"browser.start","severity":"error","file":"","path":"","message":format!("{error:#}")}]});
                println!("{}", crate::cli::envelope(false, "browser-play", result));
            }
            3
        }
    }
}

fn execute(configure: Configure, ready: &mut bool) -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let source = ProjectSource {
        manifest: args
            .next()
            .ok_or_else(|| anyhow!("Missing project manifest"))?
            .into(),
        saves: args
            .next()
            .ok_or_else(|| anyhow!("Missing browser saves directory"))?
            .into(),
        configure,
    };
    let monitor = StopMonitor::new();
    watch_launcher(Arc::clone(&monitor.shutdown))?;
    let (mut server, url) = http::Server::bind()?;
    let mut session = session::Session::open(source)?;
    let result = (|| -> Result<()> {
        if monitor.shutdown.load(Ordering::Acquire) {
            return Ok(());
        }
        let result = json!({"url":url,"width":WIDTH,"height":HEIGHT,"engine_version":env!("CARGO_PKG_VERSION")});
        writeln!(
            std::io::stdout().lock(),
            "{}",
            crate::cli::envelope(true, "browser-play", result)
        )?;
        std::io::stdout().flush()?;
        *ready = true;
        while !monitor.shutdown.load(Ordering::Acquire) && !session.ended() {
            session.advance(std::time::Instant::now());
            server.poll(&mut session)?;
            std::thread::sleep(Duration::from_millis(3));
        }
        Ok(())
    })();
    let cleanup = session.close();
    result.and(cleanup)
}

/// The generated process exits immediately when `run` returns. On normal End
/// the launcher still owns the writer while reaping us, so this process-lifetime
/// reader cannot be joined here. EOF, error or unexpected input requests teardown.
fn watch_launcher(shutdown: Arc<AtomicBool>) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("browser-launcher".into())
        .spawn(move || {
            // A pending synchronous read on Windows can block a game child
            // that merely queries its inherited standard input handle.
            let _ = engine_cpu::idle_stdin().read_exact(&mut [0]);
            shutdown.store(true, Ordering::Release);
        })?;
    Ok(())
}
