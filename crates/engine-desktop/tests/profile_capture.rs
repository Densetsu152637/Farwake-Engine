//! The runner starts the capture its environment asks for.
use engine_core::EngineApp;
use engine_desktop::{RunOptions, RunReport, load_with_capture, run};
use engine_project::{Project, Runtime};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Set in the child process, which runs the game.
const CHILD: &str = "PROFILE_CAPTURE_TEST_CHILD";
const CSV: &str = "ENGINE_PROFILE_CSV";
const TRACE: &str = "ENGINE_PROFILE_TRACE";

fn load_example() -> anyhow::Result<Runtime> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/assets/project.json");
    Ok(Runtime::new(Project::load(manifest)?)?)
}

fn run_example() -> anyhow::Result<RunReport> {
    run_headless(load_example()?)
}

fn run_headless(runtime: Runtime) -> anyhow::Result<RunReport> {
    let options = RunOptions {
        headless: true,
        ticks: 3,
        ..Default::default()
    };
    run(runtime, options)
}

// Each test gets an isolated environment, user data directory and load log.
fn in_child(test: &str, variables: &[(&str, &str)], check: fn()) {
    if std::env::var_os(CHILD).is_some() {
        check();
        assert!(!EngineApp::load_timing_enabled());
        std::fs::write("completed", b"ok").unwrap();
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .current_dir(directory.path())
        .stdin(Stdio::null())
        .env(CHILD, "1")
        .env_remove(CSV)
        .env_remove(TRACE)
        .env_remove("ENGINE_FRAME_TIMING")
        .env_remove("ENGINE_RENDER_BACKEND")
        .env("LOCALAPPDATA", directory.path())
        .env("XDG_DATA_HOME", directory.path())
        .env("HOME", directory.path())
        .envs(variables.iter().copied())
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
                panic!("capture child timed out or failed: {result:?}");
            }
        }
    }
}

#[test]
fn a_run_with_the_csv_variable_writes_one_row_per_tick() {
    in_child(
        "a_run_with_the_csv_variable_writes_one_row_per_tick",
        &[(CSV, "run.csv")],
        || {
            assert_eq!(run_example().unwrap().ticks, 3);
            let csv = std::fs::read_to_string("run.csv").unwrap();
            let rows: Vec<&str> = csv.lines().collect();
            assert_eq!(rows.len(), 4, "{csv}");
            assert!(rows[0].starts_with("frame,frame_ms,cpu_ms,gpu_ms"), "{csv}");
            for (tick, row) in rows[1..].iter().enumerate() {
                let frame: usize = row.split(',').next().unwrap().parse().unwrap();
                assert_eq!(frame, tick + 1, "{csv}");
            }
        },
    );
}

// Another workspace dependency can enable trace-export on engine-core. In that
// case require real trace output even without the desktop forwarding feature.
fn unsupported_trace(message: &str) -> bool {
    !cfg!(feature = "trace-export")
        && message.contains("trace export needs the trace-export feature")
}

#[test]
fn trace_only_writes_update_scopes_or_reports_the_disabled_feature() {
    in_child(
        "trace_only_writes_update_scopes_or_reports_the_disabled_feature",
        &[(TRACE, "run.json")],
        || {
            let run = run_example();
            if let Err(error) = &run
                && unsupported_trace(&format!("{error:#}"))
            {
                assert!(error.to_string().contains(TRACE), "{error:#}");
                assert!(!Path::new("run.json").exists());
                return;
            }
            assert_eq!(run.unwrap().ticks, 3);
            let trace: serde_json::Value =
                serde_json::from_slice(&std::fs::read("run.json").unwrap()).unwrap();
            let updates = trace["traceEvents"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|event| event["ph"] == "X" && event["name"] == "Update")
                .count();
            assert_eq!(updates, 3, "{trace}");
            assert!(!Path::new("run.csv").exists());

            let mut game = load_with_capture(true, load_example).unwrap();
            assert!(EngineApp::load_timing_enabled());
            game.app_mut().markers().counter("configured", 7.0);
            assert_eq!(run_headless(game).unwrap().ticks, 3);
            let fresh: serde_json::Value =
                serde_json::from_slice(&std::fs::read("run.json").unwrap()).unwrap();
            assert!(
                fresh["traceEvents"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|event| {
                        event["name"] == "configured"
                            && event["ph"] == "C"
                            && event["args"]["value"] == 7.0
                    }),
                "{fresh}"
            );
        },
    );
}

#[test]
fn trace_only_reports_an_unwritable_destination() {
    in_child(
        "trace_only_reports_an_unwritable_destination",
        &[(TRACE, "missing/unwritable.json")],
        || {
            let early = load_with_capture(true, || panic!("loaded project"))
                .err()
                .expect("startup unexpectedly succeeded");
            let prebuilt = run_example().err().expect("run unexpectedly succeeded");
            for error in [early, prebuilt] {
                let message = format!("{error:#}");
                assert!(message.contains(TRACE), "{message}");
                assert!(
                    unsupported_trace(&message) || message.contains("missing/unwritable.json"),
                    "{message}"
                );
            }
            assert!(!Path::new("missing").exists());
        },
    );
}

#[test]
fn project_only_destinations_are_rejected_without_writing_files() {
    in_child(
        "project_only_destinations_are_rejected_without_writing_files",
        &[],
        || {
            for (variable, file) in [(CSV, "project.csv"), (TRACE, "project.trace.json")] {
                let manifest = serde_json::json!({
                    "schema": 1, "name": "profile", "startup_scene": "scene.json",
                    "assets": [], (variable): file
                });
                std::fs::write("project.json", manifest.to_string()).unwrap();
                let error = Project::load("project.json").expect_err("accepted a profile path");
                assert!(
                    error
                        .to_string()
                        .contains(&format!("unknown field `{variable}`")),
                    "{error}"
                );
                assert!(!Path::new(file).exists());
            }
            // Valid project data can use the same names. Its paths stay inputs.
            let atlas = include_bytes!("../examples/assets/atlas.ppm");
            for file in ["project.csv", "project.trace.json"] {
                std::fs::write(file, atlas).unwrap();
            }
            let manifest = serde_json::json!({
                "schema": 1, "name": "profile", "startup_scene": "scene.json",
                "assets": [
                    {"id": CSV, "kind": "texture", "path": "project.csv"},
                    {"id": TRACE, "kind": "texture", "path": "project.trace.json"}
                ]
            });
            std::fs::write("project.json", manifest.to_string()).unwrap();
            std::fs::write(
                "scene.json",
                r#"{"schema":1,"scene_id":"main","entities":[]}"#,
            )
            .unwrap();
            let game =
                load_with_capture(true, || Ok(Runtime::new(Project::load("project.json")?)?))
                    .unwrap();
            assert_eq!(run_headless(game).unwrap().ticks, 3);
            assert!(EngineApp::load_timings().is_empty());
            for file in ["project.csv", "project.trace.json"] {
                assert_eq!(std::fs::read(file).unwrap(), atlas);
            }
        },
    );
}

#[test]
fn blank_variables_do_not_start_a_capture() {
    in_child(
        "blank_variables_do_not_start_a_capture",
        &[(CSV, "  "), (TRACE, "  ")],
        || {
            let loaded = load_with_capture(true, load_example).unwrap();
            assert!(!EngineApp::load_timing_enabled());
            assert_eq!(run_headless(loaded).unwrap().ticks, 3);
            assert!(EngineApp::load_timings().is_empty());
        },
    );
}

#[test]
fn a_window_report_alias_fails_before_project_loading_or_truncation() {
    in_child(
        "a_window_report_alias_fails_before_project_loading_or_truncation",
        &[(CSV, "run.csv"), ("ENGINE_FRAME_TIMING", "frame.json")],
        || {
            std::fs::write("run.csv", b"keep").unwrap();
            std::fs::hard_link("run.csv", "frame.json").unwrap();
            let error = load_with_capture(false, || panic!("loaded project"))
                .err()
                .expect("accepted aliased capture files");
            assert!(format!("{error:#}").contains("same file"), "{error:#}");
            assert_eq!(std::fs::read("run.csv").unwrap(), b"keep");
            // A headless run ignores the frame report and captures only the CSV.
            let game = load_with_capture(true, load_example).unwrap();
            assert_eq!(run_headless(game).unwrap().ticks, 3);
            assert_eq!(
                std::fs::read_to_string("run.csv").unwrap().lines().count(),
                4
            );
        },
    );
}

#[test]
fn a_prepared_window_report_stays_reserved_across_capture_replacement() {
    in_child(
        "a_prepared_window_report_stays_reserved_across_capture_replacement",
        &[("ENGINE_FRAME_TIMING", "frame.json")],
        || {
            let mut game = load_with_capture(false, load_example).unwrap();
            assert!(!EngineApp::load_timing_enabled());
            let error = game
                .app_mut()
                .start_capture(Some(Path::new("frame.json")), None)
                .unwrap_err();
            assert_eq!(error.kind(), engine_core::ErrorKind::InvalidInput);
            assert!(error.to_string().contains("same file"), "{error}");
        },
    );
}
