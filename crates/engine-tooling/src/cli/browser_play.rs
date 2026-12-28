//! Build the same native gameplay generation as `run`, with a private browser entry.
use super::{Outcome, build, errors::usage};
use crate::{artifacts, compiler::RunningGeneration};
use anyhow::Result;
use engine_project::Project;
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

const BROWSER_MAIN: &str =
    "fn main() { std::process::exit(engine_tooling::browser_play::run(gameplay::configure)); }";

pub(super) fn launch(arguments: &[OsString]) -> Result<Outcome> {
    let [manifest] = arguments else {
        return Err(usage("Expected browser-play <manifest>"));
    };
    if manifest.as_encoded_bytes().starts_with(b"--") {
        return Err(usage("Expected browser-play <manifest>"));
    }
    let project = Project::load(Path::new(manifest))?;
    if build::rust_crate(&project)?.is_none() {
        return Err(engine_project::Error::new(
            "project.rust.missing",
            "Browser Play requires the project's Rust gameplay crate",
        )
        .into());
    }
    let target = std::env::var_os("ENGINE_NATIVE_TARGET_DIR").map(PathBuf::from);
    let (mut compiler, mut request) =
        build::compile_in(&project, target, Path::new(".derived/browser"))?;
    request.main_source = BROWSER_MAIN.into();
    request.offline = std::env::var("CARGO_NET_OFFLINE").is_ok_and(|flag| flag == "true");
    let saves =
        artifacts::confined_output_directory(&project.root, Path::new(".derived/browser/saves"))?;
    let cancel = AtomicBool::new(false);
    let artifact = compiler.compile(&request, &cancel)?;
    build::prune(&request, &artifact.directory);
    let args = [manifest.clone(), saves.into_os_string()];
    // Inherit stdout so readiness reaches the caller before the foreground game exits.
    let mut child = RunningGeneration::prepare(artifact, &args, &cancel)?;
    let _lifetime = child.start_with_lifetime_pipe()?;
    Ok(wait_for_companion(&mut child, &cancel, std::io::stderr()))
}

fn wait_for_companion(
    child: &mut RunningGeneration,
    cancel: &AtomicBool,
    mut diagnostics: impl Write,
) -> Outcome {
    // A natural exit only reaps the leader. Stop must release the rest of
    // its job or process group before the launcher can report success.
    let leader = child.wait(cancel);
    let (operation, error) = match (leader, child.stop()) {
        (Ok(exit), Ok(_)) => return Outcome::Exit(exit.code.unwrap_or(3)),
        (_, Err(error)) => ("cleanup", error),
        (Err(error), Ok(_)) => ("wait", error),
    };
    // The companion owns stdout. Never repeat readiness or echo its private URL.
    let _ = writeln!(
        diagnostics,
        "Browser Play: companion {operation} failed ({})",
        error.code
    );
    Outcome::Exit(3)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browser_play::launcher_tests::{prepare, start, wait_for};
    use std::fs::{File, TryLockError};
    use std::process::{Command, Stdio};
    use std::time::Duration;

    #[test]
    #[ignore = "descendant of the browser launcher fixture"]
    fn hold_launcher_output() {
        let ready = PathBuf::from(std::env::var_os("ENGINE_GENERATION_READY_FILE").unwrap());
        let lease = File::options()
            .write(true)
            .open(ready.with_file_name("lease"))
            .unwrap();
        lease.lock().unwrap();
        std::fs::write(ready.with_file_name("holding"), b"ready").unwrap();
        // The generation owns this process. Bound its lifetime even if cleanup regresses.
        std::thread::sleep(Duration::from_secs(30));
    }

    fn exit_with_descendant(ready: &Path) {
        start(ready);
        let mut descendant = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "cli::browser_play::tests::hold_launcher_output",
                "--ignored",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::inherit())
            .spawn()
            .unwrap();
        // Leave a live process in the launcher's job or process group when the leader exits.
        assert!(wait_for(|| ready.with_file_name("holding").is_file()));
        assert!(descendant.try_wait().unwrap().is_none());
    }

    #[test]
    fn browser_launcher_reports_descendant_cleanup_failure_before_returning_success() {
        if let Some(ready) = std::env::var_os("ENGINE_GENERATION_READY_FILE") {
            exit_with_descendant(Path::new(&ready));
            return;
        }
        for inject_failure in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let lease = File::create(dir.path().join("lease")).unwrap();
            let mut child = prepare(
                dir.path(),
                "cli::browser_play::tests::browser_launcher_reports_descendant_cleanup_failure_before_returning_success",
            );
            let _lifetime = child.start_with_lifetime_pipe().unwrap();
            assert!(wait_for(|| child.try_wait().unwrap().is_some()));
            assert!(child.try_wait().unwrap().unwrap().success);
            assert!(matches!(lease.try_lock(), Err(TryLockError::WouldBlock)));
            if inject_failure {
                child.fail_cleanup_once_for_test();
            }
            let mut diagnostic = Vec::new();
            let outcome = wait_for_companion(&mut child, &AtomicBool::new(false), &mut diagnostic);
            if inject_failure {
                assert!(matches!(outcome, Outcome::Exit(3)));
                assert_eq!(
                    diagnostic,
                    b"Browser Play: companion cleanup failed (process.cleanup)\n"
                );
                // Drop retries the injected one-shot failure.
                drop(child);
            } else {
                assert!(matches!(outcome, Outcome::Exit(0)));
                assert!(diagnostic.is_empty());
                // Cleanup must already have happened while the handle is still alive.
            }
            assert!(
                wait_for(|| lease.try_lock().is_ok()),
                "launcher descendant is still live"
            );
        }
    }
}
