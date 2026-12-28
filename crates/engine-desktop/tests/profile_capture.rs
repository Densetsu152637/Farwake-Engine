//! The runner starts the capture its environment asks for.
use engine_desktop::{RunOptions, run};
use engine_project::{Project, Runtime};
use std::process::Command;

/// Set in the child process, which runs the game.
const CHILD: &str = "PROFILE_CAPTURE_TEST_CHILD";
const TEST: &str = "a_run_with_the_csv_variable_writes_one_row_per_tick";

#[test]
fn a_run_with_the_csv_variable_writes_one_row_per_tick() {
    if std::env::var_os(CHILD).is_some() {
        let manifest =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/assets/project.json");
        let runtime = Runtime::new(Project::load(manifest).unwrap()).unwrap();
        let options = RunOptions {
            headless: true,
            ticks: 3,
            ..Default::default()
        };
        assert_eq!(run(runtime, options).unwrap().ticks, 3);
        return;
    }
    // A child, so that the variable never reaches other tests of this process.
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("run.csv");
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", TEST])
        .env(CHILD, "1")
        .env("ENGINE_PROFILE_CSV", &path)
        .env_remove("ENGINE_PROFILE_TRACE")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");

    let csv = std::fs::read_to_string(&path).unwrap();
    let rows: Vec<&str> = csv.lines().collect();
    assert_eq!(rows.len(), 4, "{csv}");
    assert!(rows[0].starts_with("frame,frame_ms,cpu_ms,gpu_ms"), "{csv}");
    for (tick, row) in rows[1..].iter().enumerate() {
        let frame: usize = row.split(',').next().unwrap().parse().unwrap();
        assert_eq!(frame, tick + 1, "{csv}");
    }
}
