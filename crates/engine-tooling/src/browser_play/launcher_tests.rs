//! Exercise the real child startup barrier and launcher-loss watcher without a GPU.
use super::*;
use crate::compiler::{BuildArtifact, RunningGeneration};
use std::path::Path;
use std::time::Instant;

const LIMIT: Duration = Duration::from_secs(5);

pub(crate) fn wait_for(mut condition: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + LIMIT;
    while !condition() {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    true
}

pub(crate) fn start(ready: &Path) {
    std::fs::write(ready, b"ready").unwrap();
    let mut start = String::new();
    std::io::stdin().read_line(&mut start).unwrap();
    assert_eq!(start, "start\n");
}

fn companion(ready: &Path) {
    start(ready);
    let shutdown = Arc::new(AtomicBool::new(false));
    watch_launcher(Arc::clone(&shutdown)).unwrap();
    #[cfg(windows)]
    check_inherited_stdin(ready);
    assert!(!shutdown.load(Ordering::Acquire));
    std::fs::write(ready.with_file_name("watching"), b"watching").unwrap();
    assert!(wait_for(|| shutdown.load(Ordering::Acquire)));
}

#[cfg(windows)]
fn check_inherited_stdin(ready: &Path) {
    use std::process::{Command, Stdio};
    // Give the watcher time to reach the idle pipe before the child queries it.
    std::thread::sleep(Duration::from_millis(200));
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "browser_play::launcher_tests::query_inherited_pipe",
            "--ignored",
        ])
        .stdin(Stdio::inherit())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let mut status = None;
    if !wait_for(|| {
        status = child.try_wait().unwrap();
        status.is_some()
    }) {
        let _ = child.kill();
        child.wait().unwrap();
        panic!("inherited stdin was busy while the launcher was idle");
    }
    assert!(status.unwrap().success());
    assert!(ready.with_file_name("queried").is_file());
}

#[cfg(windows)]
#[test]
#[ignore = "helper invoked by the companion with inherited stdin"]
fn query_inherited_pipe() {
    use std::os::windows::io::AsHandle;
    let pipe = std::fs::File::from(std::io::stdin().as_handle().try_clone_to_owned().unwrap());
    // A pipe may not support all file metadata. It must answer before EOF.
    let _ = pipe.metadata();
    let ready = PathBuf::from(std::env::var_os("ENGINE_GENERATION_READY_FILE").unwrap());
    std::fs::write(ready.with_file_name("queried"), b"done").unwrap();
}

pub(crate) fn prepare(directory: &Path, test: &str) -> RunningGeneration {
    let artifact = BuildArtifact {
        fingerprint: "test".into(),
        generation: "test".into(),
        executable: std::env::current_exe().unwrap(),
        directory: directory.into(),
        diagnostics: vec![],
    };
    let args = ["--exact".into(), test.into()];
    RunningGeneration::prepare(artifact, &args, &AtomicBool::new(false)).unwrap()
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
    let mut child = prepare(
        dir.path(),
        "browser_play::launcher_tests::launcher_pipe_eof_requests_companion_shutdown",
    );
    let lifetime = child.start_with_lifetime_pipe().unwrap();
    assert!(
        wait_for(|| dir.path().join("watching").is_file()),
        "companion could not finish its startup checks before launcher EOF"
    );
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
