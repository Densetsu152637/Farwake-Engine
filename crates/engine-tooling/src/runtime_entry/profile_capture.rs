//! Run the generated game's entry in isolation. Load timing and its history are process-wide.
use super::{EngineApp, execute_arguments};
use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const CHILD: &str = "ENGINE_TEST_STARTUP_CAPTURE";
const CASE: &str = "runtime_entry::profile_capture::desktop_capture_covers_project_startup";

fn arguments(manifest: &Path) -> [OsString; 4] {
    [
        manifest.into(),
        "--headless".into(),
        "--ticks".into(),
        "1".into(),
    ]
}

fn atlas_loads() -> usize {
    EngineApp::load_timings()
        .iter()
        .filter(|load| load.kind == "texture" && load.path.ends_with("atlas.ppm") && load.succeeded)
        .count()
}

fn exercise_startup() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../engine-desktop/examples/assets/project.json");
    let game = arguments(&manifest);
    let missing = arguments(Path::new("absent.json"));
    assert!(!EngineApp::load_timing_enabled());

    // A bad output must win even over a missing manifest, before gameplay can run.
    for args in [&missing, &game] {
        let error = execute_arguments(args, |_| panic!("configuration ran")).unwrap_err();
        let message = format!("{error:#}");
        assert!(
            message.contains("ENGINE_PROFILE_CSV") && message.contains("run.csv"),
            "{message}"
        );
        assert!(!EngineApp::load_timing_enabled());
    }
    assert_eq!(atlas_loads(), 0);

    std::fs::create_dir("output").unwrap();
    std::fs::write("output/run.csv", b"previous capture").unwrap();
    let error = execute_arguments(&missing, |_| panic!("configuration ran")).unwrap_err();
    assert!(error.to_string().contains("project.file.io"), "{error:#}");
    assert!(!EngineApp::load_timing_enabled());
    assert_eq!(
        std::fs::read("output/run.csv").unwrap(),
        b"previous capture"
    );

    let report = execute_arguments(&game, |app| {
        assert!(EngineApp::load_timing_enabled());
        // Both manifest validation and eager runtime content construction read the atlas.
        assert_eq!(atlas_loads(), 2, "{:?}", EngineApp::load_timings());
        app.markers().counter("startup", 7.0);
        std::fs::rename("output/run.csv", "output/original.csv")?;
        Ok(())
    })
    .unwrap();
    assert_eq!(report["ticks"], 1);
    assert!(!EngineApp::load_timing_enabled());
    assert!(!Path::new("output/run.csv").exists(), "capture reopened");
    let csv = std::fs::read_to_string("output/original.csv").unwrap();
    assert!(
        csv.lines()
            .next()
            .unwrap()
            .split(',')
            .any(|column| column == "startup"),
        "{csv}"
    );
    assert_eq!(csv.lines().count(), 2, "{csv}");

    // The failed run must release only its own timing request.
    EngineApp::set_load_timing(true);
    let error =
        execute_arguments(&game, |_| Err(engine_core::Error::msg("configure failed"))).unwrap_err();
    assert!(error.to_string().contains("configure failed"), "{error:#}");
    assert!(EngineApp::load_timing_enabled());
    EngineApp::set_load_timing(false);
    assert!(!EngineApp::load_timing_enabled());
}

#[test]
fn desktop_capture_covers_project_startup() {
    if std::env::var_os(CHILD).is_some() {
        exercise_startup();
        std::fs::write("completed", b"ok").unwrap();
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", CASE, "--nocapture"])
        .current_dir(directory.path())
        .stdin(Stdio::null())
        .env(CHILD, "1")
        .env("ENGINE_PROFILE_CSV", "output/run.csv")
        .env_remove("ENGINE_PROFILE_TRACE")
        .env_remove("ENGINE_GENERATION_STOP_FILE")
        .env_remove("ENGINE_RENDER_BACKEND")
        .env("LOCALAPPDATA", directory.path())
        .env("XDG_DATA_HOME", directory.path())
        .env("HOME", directory.path())
        .spawn()
        .unwrap();
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                assert!(status.success(), "{status}");
                assert!(directory.path().join("completed").is_file());
                return;
            }
            Ok(None) if start.elapsed() < Duration::from_secs(60) => {
                std::thread::sleep(Duration::from_millis(20));
            }
            result => {
                let _ = child.kill();
                child.wait().unwrap();
                panic!("startup capture child timed out or failed: {result:?}");
            }
        }
    }
}
