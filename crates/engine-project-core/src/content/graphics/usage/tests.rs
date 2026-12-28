use super::*;
use crate::content::graphics::{BlockFormat, cook_all, measure_all};
use serde_json::json;
use std::fs;

fn project_with_textures(count: usize) -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("start.scene"),
        r#"{"schema":1,"scene_id":"start","entities":[]}"#,
    )
    .unwrap();
    let mut assets = Vec::new();
    let mut materials = Vec::new();
    for i in 0..count {
        let id = format!("map{i}");
        let path = format!("map{i}.ppm");
        fs::write(
            root.join(&path),
            format!("P3 4 4 255 {}", "128 128 255 ".repeat(16)),
        )
        .unwrap();
        assets.push(json!({"id":id,"path":path,"kind":"texture"}));
        materials.push(json!({"normal_texture":id}));
    }
    fs::write(root.join("materials.json"), json!(materials).to_string()).unwrap();
    let manifest = root.join("project.json");
    fs::write(
        &manifest,
        json!({"schema":1,"name":"scan","startup_scene":"start.scene","assets":assets}).to_string(),
    )
    .unwrap();
    let project = Project::load(manifest).unwrap();
    (dir, project)
}

#[test]
fn each_batch_scans_once_and_retains_only_texture_ids() {
    let (_dir, project) = project_with_textures(24);
    let unrelated: Vec<_> = (0..4096).map(|i| format!("unrelated-{i}")).collect();
    fs::write(
        project.root.join("catalogue.json"),
        json!(unrelated).to_string(),
    )
    .unwrap();
    let mut scan = Scan::new(&project, LIMITS);
    scan.scan_project(&project).unwrap();
    assert_eq!(scan.usage.len(), 24);
    let before = SCANS.get();
    let rows = measure_all(&project).unwrap();
    assert_eq!(SCANS.get() - before, 1);
    assert_eq!(rows.len(), 24);
    assert!(
        rows.iter()
            .all(|row| row.blocks.unwrap().format == BlockFormat::Bc5)
    );
    cook_all(&project).unwrap();
    assert_eq!(SCANS.get() - before, 2);
}

#[test]
fn exhausting_any_budget_discards_the_entire_normal_only_claim() {
    let (_dir, project) = project_with_textures(2);
    let mut scan = Scan::new(&project, LIMITS);
    scan.scan_project(&project).unwrap();
    let exact = Budget {
        visits: LIMITS.visits - scan.remaining.visits,
        bytes: LIMITS.bytes - scan.remaining.bytes,
        path_bytes: LIMITS.path_bytes - scan.remaining.path_bytes,
    };
    assert_eq!(classify(&project, exact).len(), 2);
    for budget in [
        Budget {
            visits: exact.visits - 1,
            ..exact
        },
        Budget {
            bytes: exact.bytes - 1,
            ..exact
        },
        Budget {
            path_bytes: exact.path_bytes - 1,
            ..exact
        },
    ] {
        assert!(classify(&project, budget).is_empty());
    }
    let mut deep = project.root.clone();
    for _ in 0..=MAX_DEPTH {
        deep.push("d");
    }
    fs::create_dir_all(&deep).unwrap();
    assert!(normal_only(&project).is_empty());
}

#[test]
fn non_json_partition_cells_and_font_documents_keep_colour_channels() {
    let (_dir, project) = project_with_textures(3);
    fs::write(
        project.root.join("world.partition"),
        r#"{"schema":1,"cell_size":8,
        "cells":[{"key":[0,0,0],"file":"cell.scene","entities":1}]}"#,
    )
    .unwrap();
    fs::write(
        project.root.join("cell.scene"),
        r#"{"schema":1,"scene_id":"cell","entities":[
        {"id":"plane","name":"Plane","components":{"Transform":{"position":[0,0,0]},
        "SpriteRenderer":{"texture":"map0"}}}]}"#,
    )
    .unwrap();
    fs::write(
        project.root.join("atlas.font"),
        r#"{"schema":1,"texture":"map1","lineHeight":1,"fallback":63,
        "glyphs":[{"codepoint":63,"source":[0,0,1,1],"advance":1,"bearing":[0,0]}]}"#,
    )
    .unwrap();
    let mut manifest: Value =
        serde_json::from_slice(&fs::read(&project.manifest).unwrap()).unwrap();
    manifest["assets"].as_array_mut().unwrap().extend([
        json!({"id":"world","kind":"partition","path":"world.partition"}),
        json!({"id":"font","kind":"font","path":"atlas.font"}),
    ]);
    fs::write(&project.manifest, manifest.to_string()).unwrap();
    let project = Project::load(&project.manifest).unwrap();
    assert_eq!(normal_only(&project), HashSet::from([String::from("map2")]));
}

#[cfg(unix)]
#[test]
fn linked_directories_do_not_expand_the_scan_or_preserve_partial_claims() {
    let (_dir, project) = project_with_textures(1);
    std::os::unix::fs::symlink(&project.root, project.root.join("loop")).unwrap();
    assert!(normal_only(&project).is_empty());
}
