//! Preserve MCP edits for the existing FogVolume component. The registration probe
//! is available only in engine-project-core's own tests.

mod common;

use common::*;
use serde_json::{Value, json};
use std::{fs, path::Path};

const START: &str = "scenes/start.json";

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

#[test]
fn mcp_preserves_fog_volume_set_and_remove() {
    let dir = fixture();
    let root = dir.path();
    let schema = data(root, "component_schema", json!({"component": "FogVolume"}));
    let example = schema["components"][0]["example"].clone();
    write(
        root,
        "entity_create",
        json!({"scene":START,"expected_revision":revision(root, START),"id":"mist",
            "components":{"Transform":{"position":[0,0,0]}}}),
    );

    write(
        root,
        "component_set",
        json!({"scene":START,"expected_revision":revision(root, START),"entity":"mist",
            "component":"FogVolume","value":example}),
    );
    assert!(components(root, "mist")["FogVolume"].is_object());

    write(
        root,
        "component_remove",
        json!({"scene":START,"expected_revision":revision(root, START),"entity":"mist",
            "component":"FogVolume"}),
    );
    let after = components(root, "mist");
    assert!(after.get("FogVolume").is_none(), "{after}");
    assert!(after["Transform"].is_object(), "{after}");
}
