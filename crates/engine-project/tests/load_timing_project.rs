//! Timing the project's standalone map validation and the runtime's locale construction.
use engine_core::{EngineApp, LoadTiming};
use engine_project::{Project, localization::Localization};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

// Both the manual switch and the log are process-wide, including during untimed setup.
static TIMING: Mutex<()> = Mutex::new(());

fn manifest(root: &Path, assets: Value) -> PathBuf {
    fs::write(
        root.join("scene.json"),
        r#"{"schema":1,"scene_id":"main","entities":[]}"#,
    )
    .unwrap();
    let path = root.join("project.json");
    let project = json!({"schema":1,"name":"timing","startup_scene":"scene.json","assets":assets});
    fs::write(&path, project.to_string()).unwrap();
    path
}

fn timed<T>(load: impl FnOnce() -> T) -> (T, Vec<LoadTiming>) {
    let before = EngineApp::load_timings().len();
    EngineApp::set_load_timing(true);
    let result = load();
    EngineApp::set_load_timing(false);
    (result, EngineApp::load_timings().split_off(before))
}

fn assert_load(records: &[LoadTiming], path: &Path, kind: &str, succeeded: bool) {
    let mut found = records.iter().filter(|r| r.path == path);
    let record = found
        .next()
        .unwrap_or_else(|| panic!("missing {kind} load of {}", path.display()));
    assert_eq!(found.count(), 0, "extra load of {}", path.display());
    assert_eq!((record.kind, record.succeeded), (kind, succeeded));
    assert!(record.read_ns > 0 && record.decode_ns > 0, "{record:?}");
}

#[test]
fn runtime_localization_times_each_table_after_project_validation() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("menu.ftl"), "start = Jouer\n").unwrap();
    fs::write(root.join("game.ftl"), "pause = Pause\n").unwrap();
    let config = json!({
        "schema":1, "default_locale":"fr", "available_locales":["fr"],
        "resources":[{"locale":"fr","paths":["menu.ftl","game.ftl"]}]
    });
    fs::write(root.join("locale.json"), config.to_string()).unwrap();
    let path = manifest(
        root,
        json!([
            {"id":"locale","kind":"locale_config","path":"locale.json"},
            {"id":"menu","kind":"string_table","path":"menu.ftl"},
            {"id":"game","kind":"string_table","path":"game.ftl"}
        ]),
    );

    let _guard = TIMING.lock().unwrap_or_else(PoisonError::into_inner);
    let before = EngineApp::load_timings().len();
    let project = Project::load(path).unwrap();
    assert_eq!(EngineApp::load_timings().len(), before);
    let menu = project.resolve_asset("menu").unwrap();
    let game = project.resolve_asset("game").unwrap();
    let load = || Localization::from_project(&project);
    let (result, records) = timed(load);
    let locale = result.unwrap().unwrap();
    assert_eq!(locale.text("start"), "Jouer");
    assert_eq!(locale.text("pause"), "Pause");
    assert_load(&records, &menu, "string_table", true);
    assert_load(&records, &game, "string_table", true);

    fs::write(&game, "start = Rejouer\n").unwrap();
    let expected = load().err().unwrap().diagnostics;
    assert_eq!(expected[0].code, "locale.duplicate_message");
    assert_eq!(expected[0].file, Path::new("game.ftl"));
    let (result, records) = timed(load);
    assert_eq!(result.err().unwrap().diagnostics, expected);
    assert_load(&records, &menu, "string_table", true);
    assert_load(&records, &game, "string_table", false);
}

#[test]
fn project_validation_times_an_unused_tilemap_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let map = root.join("level.json");
    fs::write(&map, r#"{"version":1,"layers":[]}"#).unwrap();
    let path = manifest(
        root,
        json!([{"id":"level","kind":"tilemap","path":"level.json"}]),
    );
    let _guard = TIMING.lock().unwrap_or_else(PoisonError::into_inner);
    let load = || Project::load(&path);
    let (project, records) = timed(load);
    let file = project.unwrap().resolve_asset("level").unwrap();
    assert_load(&records, &file, "tilemap", true);

    fs::write(map, "{ not json").unwrap();
    let before = EngineApp::load_timings().len();
    let expected = load().err().unwrap().diagnostics;
    assert_eq!(expected[0].code, "tilemap.malformed");
    assert_eq!(EngineApp::load_timings().len(), before);
    let (result, records) = timed(load);
    assert_eq!(result.err().unwrap().diagnostics, expected);
    assert_load(&records, &file, "tilemap", false);
}
