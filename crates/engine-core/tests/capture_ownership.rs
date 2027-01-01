//! One process for the global load timing switch and its overlapping owners.
use engine_core::EngineApp;

#[test]
fn automatic_load_timing_lasts_only_while_a_capture_or_manual_owner_needs_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut first = EngineApp::new();
    let mut second = EngineApp::new();
    assert!(!EngineApp::load_timing_enabled());
    first
        .start_capture(Some(&dir.path().join("first.csv")), None)
        .unwrap();
    second
        .start_capture(Some(&dir.path().join("second.csv")), None)
        .unwrap();
    first.shutdown().unwrap();
    assert!(EngineApp::load_timing_enabled());
    drop(second);
    assert!(!EngineApp::load_timing_enabled());

    EngineApp::set_load_timing(true);
    let mut app = EngineApp::new();
    app.start_capture(Some(&dir.path().join("run.csv")), None)
        .unwrap();
    app.shutdown().unwrap();
    assert!(EngineApp::load_timing_enabled());
    EngineApp::set_load_timing(false);
    assert!(!EngineApp::load_timing_enabled());
}
