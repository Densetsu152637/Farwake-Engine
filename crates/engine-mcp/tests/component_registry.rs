//! Follow the single FogVolume registration through the schema, MCP edits and runtime.
//! RegistrationProbe stays private to engine-project-core's unit tests.

mod common;

use common::*;
use engine_mcp::{COMPONENT_NAMES, component_docs};
use engine_project::{Project, Runtime, rendering3d::FogVolume, services::snapshot_entity};
use serde_json::{Value, json};
use std::{fs, path::Path};

const START: &str = "scenes/start.json";
const FOG: &str = "FogVolume";

fn documented_fog(root: &Path) -> Value {
    let index = COMPONENT_NAMES
        .iter()
        .position(|&name| name == FOG)
        .unwrap();
    let doc = &component_docs()[index];
    assert_eq!(doc.name, FOG);
    assert_eq!(doc.requires, ["Transform"]);
    let schema = data(root, "component_schema", json!({"component": FOG}));
    let published = &schema["components"][0];
    assert_eq!(published["name"], FOG);
    assert_eq!(published["example"], doc.example);
    published["example"].clone()
}

fn components(root: &Path, id: &str) -> Value {
    let scene: Value = serde_json::from_slice(&fs::read(root.join(START)).unwrap()).unwrap();
    scene["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entity| entity["id"] == id)
        .unwrap()["components"]
        .clone()
}

fn check_spawn_snapshot_and_validation(root: &Path) {
    let project = Project::load(root.join("project.json")).unwrap();
    let mut scene = project.scene.clone();
    scene.validate().unwrap();
    let mist = scene.entities.iter_mut().find(|e| e.id == "mist").unwrap();
    let runtime = Runtime::new(project).unwrap();
    let entity = runtime.entity("mist").unwrap();
    let world = runtime.app().world();
    let fog = world.get::<FogVolume>(entity).unwrap();
    assert_eq!(fog.density, 0.75);
    assert_eq!(mist.components.fog_volume.as_ref(), Some(fog));
    assert_eq!(snapshot_entity(world, entity).unwrap(), *mist);

    mist.components.transform = None;
    let error = scene.validate().unwrap_err();
    assert_eq!(error.diagnostics[0].code, "scene.component.invalid");
    assert_eq!(error.diagnostics[0].path, "mist");
    assert_eq!(error.diagnostics[0].message, "FogVolume requires Transform");
}

#[test]
fn mcp_preserves_fog_volume_set_and_remove() {
    let dir = fixture();
    let root = dir.path();
    let mut example = documented_fog(root);
    example["density"] = json!(0.75);
    let created = write(
        root,
        "entity_create",
        json!({"scene":START,"expected_revision":revision(root, START),"id":"mist",
            "components":{"Transform":{"position":[3,4,5]}}}),
    );
    assert_eq!(created["ok"], true, "{created}");
    let before = components(root, "mist");
    assert_eq!(before["Transform"]["position"], json!([3.0, 4.0, 5.0]));
    assert!(before.get(FOG).is_none());

    let set = write(
        root,
        "component_set",
        json!({"scene":START,"expected_revision":created["revision"],"entity":"mist",
            "component":FOG,"value":example}),
    );
    assert_eq!(set["ok"], true, "{set}");
    assert_ne!(set["revision"], created["revision"]);
    assert_eq!(set["entity"]["components"][FOG]["density"], 0.75);
    assert_eq!(components(root, "mist")["Transform"], before["Transform"]);
    check_spawn_snapshot_and_validation(root);

    let saved = fs::read(root.join(START)).unwrap();
    let rejected = write(
        root,
        "component_set",
        json!({"scene":START,"expected_revision":set["revision"],"entity":"mist",
            "component":FOG,"value":{"density":11}}),
    );
    assert_eq!(error_code(&rejected), "fog_volume.invalid", "{rejected}");
    assert_eq!(fs::read(root.join(START)).unwrap(), saved);

    let removed = write(
        root,
        "component_remove",
        json!({"scene":START,"expected_revision":set["revision"],"entity":"mist",
            "component":FOG}),
    );
    assert_eq!(removed["ok"], true, "{removed}");
    assert_eq!(removed["revision"], created["revision"]);
    assert!(removed["entity"]["components"].get(FOG).is_none());
    assert_eq!(components(root, "mist"), before);
}
