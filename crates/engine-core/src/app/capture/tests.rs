use super::*;
use crate::Stage;

fn lines(path: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap();
    text.lines().map(str::to_owned).collect()
}

#[test]
fn a_long_run_streams_one_csv_row_per_frame_with_bounded_memory() {
    const FRAMES: u64 = 20_000;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("run.csv");
    let mut app = EngineApp::new();
    app.set_profile_capacity(1).unwrap();
    app.start_capture(Some(&path), None).unwrap();
    let markers = app.markers();
    let mut ticks = 0_u32;
    app.schedule_mut(Stage::Update).add_systems(move || {
        ticks += 1;
        markers.counter("enemies", f64::from(ticks));
        markers.gpu_frame_time(2_000_000);
        let _scope = markers.scope("think");
    });
    app.tick(0.1).unwrap();
    app.tick(0.1).unwrap();
    // Rows reach the file while the app runs, not only at shutdown.
    for _ in 2..FRAMES {
        app.tick(0.1).unwrap();
    }
    assert!(std::fs::metadata(&path).unwrap().len() > 100_000);
    assert_eq!(
        app.markers().buffer_capacity(),
        0,
        "a CSV capture keeps no events"
    );
    assert_eq!(app.markers().counters().len(), 1);
    app.shutdown().unwrap();

    let lines = lines(&path);
    assert_eq!(lines[0], "frame,frame_ms,cpu_ms,gpu_ms,enemies,other");
    assert_eq!(lines.len() as u64, FRAMES + 1);
    for (row, line) in (1..).zip(&lines[1..]) {
        let cells: Vec<&str> = line.split(',').collect();
        assert_eq!(cells.len(), 6, "{line}");
        assert_eq!(cells[0], row.to_string());
        assert!(cells[1].parse::<f64>().unwrap() >= 0.0);
        assert!(cells[2].parse::<f64>().unwrap() >= 0.0);
        assert_eq!(cells[3], "2.000000");
        assert_eq!(cells[4], row.to_string());
    }
}

#[test]
fn counters_added_after_the_header_go_to_the_other_column() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("late.csv");
    let mut app = EngineApp::new();
    app.start_capture(Some(&path), None).unwrap();
    app.tick(0.1).unwrap();
    app.markers().counter("late,one", 4.0);
    app.tick(0.1).unwrap();
    app.shutdown().unwrap();

    let lines = lines(&path);
    assert_eq!(lines[0], "frame,frame_ms,cpu_ms,gpu_ms,other");
    assert!(lines[2].ends_with(",\"late,one=4\""), "{}", lines[2]);
}

#[test]
fn a_csv_capture_stops_at_its_size_cap() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("capped.csv");
    let mut app = EngineApp::new();
    app.start_capped_capture(Some(&path), None, 200).unwrap();
    for _ in 0..100 {
        app.tick(0.1).unwrap();
    }
    app.shutdown().unwrap();

    let size = std::fs::metadata(&path).unwrap().len();
    assert!(size > 0 && size <= 200, "{size}");
}

#[test]
fn an_unwritable_capture_path_is_an_error() {
    let directory = tempfile::tempdir().unwrap();
    let missing = directory.path().join("missing").join("run.csv");
    let mut app = EngineApp::new();
    let error = app.start_capture(Some(&missing), None).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidInput);
    assert!(error.to_string().contains("run.csv"), "{error}");
}

#[test]
fn a_stop_request_inside_a_tick_keeps_its_row() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("stop.csv");
    let mut app = EngineApp::new();
    app.start_capture(Some(&path), None).unwrap();
    app.schedule_mut(Stage::Update).add_systems(
        |mut control: bevy_ecs::prelude::ResMut<crate::RuntimeControl>| {
            control.request_stop();
        },
    );
    app.tick(0.1).unwrap();
    app.shutdown().unwrap();

    assert_eq!(lines(&path).len(), 2);
}

#[cfg(not(feature = "trace-export"))]
#[test]
fn without_the_feature_no_trace_is_written() {
    let directory = tempfile::tempdir().unwrap();
    let trace = directory.path().join("trace.json");
    let csv = directory.path().join("run.csv");
    let mut app = EngineApp::new();
    let error = app.start_capture(Some(&csv), Some(&trace)).unwrap_err();
    assert!(error.to_string().contains("trace-export"), "{error}");
    app.tick(0.1).unwrap();
    app.shutdown().unwrap();
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
}

#[cfg(feature = "trace-export")]
mod trace_export {
    use super::*;
    use serde_json::Value;

    #[test]
    fn the_trace_has_the_chrome_schema_with_nested_markers_counters_and_thread_names() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("trace.json");
        let mut app = EngineApp::new();
        app.start_capture(None, Some(&path)).unwrap();
        let markers = app.markers();
        app.schedule_mut(Stage::Update).add_systems(move || {
            let markers = markers.clone();
            std::thread::Builder::new()
                .name("game-worker".into())
                .spawn(move || {
                    let _outer = markers.scope("outer");
                    let _inner = markers.scope("inner");
                    markers.counter("enemies", 3.0);
                })
                .unwrap()
                .join()
                .unwrap();
        });
        app.tick(0.1).unwrap();
        app.shutdown().unwrap();

        let trace: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let events = trace["traceEvents"].as_array().unwrap();
        let named = |name: &str| events.iter().find(|e| e["name"] == name).unwrap();
        for event in events {
            assert!(event["pid"].is_u64() && event["tid"].is_u64(), "{event}");
            match event["ph"].as_str().unwrap() {
                "X" => assert!(event["ts"].is_number() && event["dur"].is_number()),
                "C" => assert!(event["ts"].is_number() && event["args"]["value"].is_number()),
                "M" => assert!(event["args"]["name"].is_string()),
                other => panic!("unknown phase {other}"),
            }
        }
        let (outer, inner, enemies) = (named("outer"), named("inner"), named("enemies"));
        assert_eq!(enemies["args"]["value"], 3.0);
        assert_eq!(inner["tid"], outer["tid"]);
        let end = |e: &Value| e["ts"].as_f64().unwrap() + e["dur"].as_f64().unwrap();
        assert!(inner["ts"].as_f64() >= outer["ts"].as_f64());
        // Microsecond floats round, so allow one nanosecond at the shared end.
        assert!(end(inner) <= end(outer) + 0.001);
        assert!(events.iter().any(|e| e["ph"] == "M"
            && e["tid"] == outer["tid"]
            && e["args"]["name"] == "game-worker"));
        assert_eq!(named("Update")["ph"], "X");
    }

    #[test]
    fn a_trace_stops_at_its_size_cap_and_stays_valid() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("capped.json");
        let mut app = EngineApp::new();
        app.start_capped_capture(None, Some(&path), 1_024).unwrap();
        for _ in 0..1_000 {
            app.markers().counter("enemies", 1.0);
        }
        app.shutdown().unwrap();

        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.len() <= 1_024, "{}", bytes.len());
        let trace: Value = serde_json::from_slice(&bytes).unwrap();
        assert!(trace["otherData"]["omittedEvents"].as_u64().unwrap() > 0);
    }
}
