//! Each project loader records its file read time and decode time (ast-perf-markers check 3).

use crate::{Asset, Project};
use engine_core::EngineApp;
use std::fs;

fn project(assets: &[(&str, &str, &str, &[u8])]) -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("scene.json"),
        r#"{"schema":1,"scene_id":"scene","entities":[]}"#,
    )
    .unwrap();
    fs::write(
        root.join("project.json"),
        r#"{"schema":1,"name":"timing","startup_scene":"scene.json","assets":[]}"#,
    )
    .unwrap();
    let mut project = Project::load(root.join("project.json")).unwrap();
    for (id, kind, file, bytes) in assets {
        fs::write(root.join(file), bytes).unwrap();
        project.assets.insert(
            (*id).into(),
            Asset {
                id: (*id).into(),
                path: (*file).into(),
                kind: (*kind).into(),
            },
        );
    }
    (dir, project)
}

/// Asserts the one record of the asset `id`: its kind, success and both times.
fn assert_timed(project: &Project, id: &str, kind: &str) {
    let path = project.resolve_asset(id).unwrap();
    let records = EngineApp::load_timings();
    let found: Vec<_> = records.iter().filter(|r| r.path == path).collect();
    assert_eq!(found.len(), 1, "{}", path.display());
    assert_eq!((found[0].kind, found[0].succeeded), (kind, true));
    assert!(found[0].read_ns > 0 && found[0].decode_ns > 0);
}

#[test]
fn an_animation_clip_load_records_read_and_decode_time() {
    EngineApp::set_load_timing(true);
    let (_dir, project) = project(&[(
        "walk",
        "animation",
        "walk.json",
        br#"{"version":1,"duration":1.0,"joints":1}"#,
    )]);
    crate::simulation::load_clip(&project, "walk").unwrap();
    assert_timed(&project, "walk", "animation");
}

#[test]
fn a_string_table_load_records_read_and_decode_time() {
    EngineApp::set_load_timing(true);
    let (_dir, project) = project(&[("en", "string_table", "en.ftl", b"hello = Hi\n")]);
    crate::localization::load_string_table(&project.resolve_asset("en").unwrap()).unwrap();
    assert_timed(&project, "en", "string_table");
}

#[test]
fn tileset_and_tilemap_loads_record_read_and_decode_time() {
    EngineApp::set_load_timing(true);
    let (_dir, project) = project(&[
        ("atlas", "texture", "atlas.ppm", b"P3 1 1 255 1 2 3"),
        (
            "tiles",
            "tileset",
            "tiles.json",
            br#"{"version":1,"texture":"atlas","tile_size":[1,1]}"#,
        ),
        (
            "map",
            "tilemap",
            "map.json",
            br#"{"version":1,"layers":[]}"#,
        ),
    ]);
    let (tileset, _) = crate::world::tilemap::load_tileset(&project, "tiles").unwrap();
    crate::world::tilemap::load_tilemap(&project, "map", &tileset).unwrap();
    assert_timed(&project, "tiles", "tileset");
    assert_timed(&project, "map", "tilemap");
}

#[test]
fn a_terrain_load_records_read_and_decode_time() {
    EngineApp::set_load_timing(true);
    let field = engine_terrain::Heightfield::new(64, 64, 1.0).unwrap();
    let bytes = engine_terrain::asset::encode(&field);
    let (_dir, project) = project(&[("ground", "terrain", "ground.terrain", &bytes)]);
    crate::world::terrain::load_terrain(&project, "ground").unwrap();
    assert_timed(&project, "ground", "terrain");
}

#[test]
fn a_foliage_load_records_read_and_decode_time() {
    EngineApp::set_load_timing(true);
    let types = [engine_foliage::FoliageType::new("grass", "blade")];
    let field = engine_foliage::FoliageField::new(8.0).unwrap();
    let bytes = engine_foliage::asset::encode(&types, &field).unwrap();
    let (_dir, project) = project(&[("meadow", "foliage", "meadow.foliage", &bytes)]);
    crate::world::foliage::load_foliage(&project, "meadow").unwrap();
    assert_timed(&project, "meadow", "foliage");
}
