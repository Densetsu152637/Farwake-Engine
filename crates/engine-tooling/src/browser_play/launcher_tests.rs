//! Exercise the real child startup barrier and launcher-loss watcher without a GPU.
use super::*;
use crate::compiler::{BuildArtifact, RunningGeneration};
use std::path::Path;
use std::time::Instant;

const LIMIT: Duration = Duration::from_secs(5);

fn wait_for(mut condition: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + LIMIT;
    while !condition() {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    true
}

fn companion(ready: &Path) {
    std::fs::write(ready, b"ready").unwrap();
    let mut start = String::new();
    std::io::stdin().read_line(&mut start).unwrap();
    assert_eq!(start, "start\n");
    let shutdown = Arc::new(AtomicBool::new(false));
    watch_launcher(Arc::clone(&shutdown)).unwrap();
    std::fs::write(ready.with_file_name("watching"), b"watching").unwrap();
    assert!(wait_for(|| shutdown.load(Ordering::Acquire)));
}

#[test]
fn launcher_pipe_eof_requests_companion_shutdown() {
    // Re-enter just this test in a child. The normal generation helper sets
    // its unique ready path and owns child cleanup on every assertion failure.
    if let Some(ready) = std::env::var_os("ENGINE_GENERATION_READY_FILE") {
        companion(Path::new(&ready));
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let artifact = BuildArtifact {
        fingerprint: "test".into(),
        generation: "test".into(),
        executable: std::env::current_exe().unwrap(),
        directory: dir.path().into(),
        diagnostics: vec![],
    };
    let args = [
        "--exact".into(),
        "browser_play::launcher_tests::launcher_pipe_eof_requests_companion_shutdown".into(),
    ];
    let mut child = RunningGeneration::prepare(artifact, &args, &AtomicBool::new(false)).unwrap();
    let lifetime = child.start_with_lifetime_pipe().unwrap();
    assert!(wait_for(|| dir.path().join("watching").is_file()));
    assert!(child.try_wait().unwrap().is_none());
    // Match default signal termination: no cooperative stop file is sent.
    drop(lifetime);
    let mut exit = None;
    assert!(wait_for(|| {
        exit = child.try_wait().unwrap();
        exit.is_some()
    }));
    assert_eq!(exit.unwrap().code, Some(0));
}
