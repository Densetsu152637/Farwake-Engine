mod common;
use common::*;
use engine_project::simulation::{NavOverlay, load_navmesh_file};
use serde_json::{Value, json};
use std::fs;
fn nav_fixture() -> tempfile::TempDir {
    let dir = fixture();
    fs::write(
        dir.path().join("assets/triangle.mesh"),
        json!({"vertices":[
        {"position":[0,0,0],"uv":[0,0],"color":[1,1,1,1]},
        {"position":[10,0,0],"uv":[0,0],"color":[1,1,1,1]},
        {"position":[10,0,10],"uv":[0,0],"color":[1,1,1,1]},
        {"position":[0,0,10],"uv":[0,0],"color":[1,1,1,1]}],"indices":[0,1,2,0,2,3]})
        .to_string(),
    )
    .unwrap();
    dir
}
fn bake_args() -> serde_json::Value {
    json!({"meshes":["asset:mesh"],"output":"assets/nav.json","obstacles":[{"min":[4,-1,3],"max":[6,3,7]}]})
}
#[test]
fn mcp_bakes_queries_and_registers_shared_navigation_asset() {
    let dir = nav_fixture();
    let result = write(dir.path(), "navigation_bake", bake_args());
    assert_eq!(result["ok"], true, "{result}");
    assert!(result["polygons"].as_u64().unwrap() > 0);
    let result = data(
        dir.path(),
        "navigation_query",
        json!({"path":"assets/nav.json","start":[2,0,5],"goal":[8,0,5]}),
    );
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(result["status"], "reached");
    assert!(result["points"].as_array().unwrap().len() > 2);
    assert_eq!(result["links"], json!([]));
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.path().join("project.json")).unwrap()).unwrap();
    manifest["assets"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"nav","kind":"navigation","path":"assets/nav.json"}));
    fs::write(dir.path().join("project.json"), manifest.to_string()).unwrap();
    let project = engine_project::Project::load(dir.path().join("project.json")).unwrap();
    let info = data(dir.path(), "asset_info", json!({"asset":"nav"}));
    assert!(info["details"]["polygons"].as_u64().unwrap() > 0, "{info}");
    let listed = data(dir.path(), "asset_list", json!({"kind":"navigation"}));
    assert_eq!(listed["count"], 1, "{listed}");
    assert!(
        engine_project::simulation::load_navmesh(&project, "nav")
            .unwrap()
            .polygon_count()
            > 0
    );
    let result = data(
        dir.path(),
        "navigation_query",
        json!({"path":"assets/nav.json","start":[2,0,5],"goal":[8,0,5],"query":{"max_expansions":0}}),
    );
    assert_eq!(result["status"], "budget_exceeded", "{result}");
    assert_eq!(result["links"], json!([]));
}
#[test]
fn bake_is_write_gated_confined_and_never_overwrites() {
    let dir = nav_fixture();
    let result = exchange(
        dir.path(),
        read_only(),
        &[modern(
            1,
            "tools/call",
            json!({"name":"navigation_bake","arguments":bake_args()}),
        )],
    );
    assert_eq!(result[0]["error"]["code"], -32602);
    assert!(!dir.path().join("assets/nav.json").exists());
    for output in [
        "../nav.json",
        ".git/nav.json",
        "target/nav.json",
        "assets/triangle.mesh",
        "C:/nav.json",
    ] {
        let mut args = bake_args();
        args["output"] = json!(output);
        assert_eq!(write(dir.path(), "navigation_bake", args)["ok"], false);
    }
    assert_eq!(
        write(dir.path(), "navigation_bake", bake_args())["ok"],
        true
    );
    let before = fs::read(dir.path().join("assets/nav.json")).unwrap();
    assert_eq!(
        write(dir.path(), "navigation_bake", bake_args())["ok"],
        false
    );
    assert_eq!(
        fs::read(dir.path().join("assets/nav.json")).unwrap(),
        before
    );
    let result = data(
        dir.path(),
        "navigation_query",
        json!({"path":"../nav.json","start":[0,0,0],"goal":[1,0,1]}),
    );
    assert_eq!(result["ok"], false);
    let mut args = bake_args();
    args["output"] = json!("assets/invalid.json");
    args["settings"] = json!({"cell_size":0});
    assert_eq!(write(dir.path(), "navigation_bake", args)["ok"], false);
    assert!(!dir.path().join("assets/invalid.json").exists());
}
#[test]
fn mcp_query_honours_area_filters_and_partial_paths() {
    let dir = nav_fixture();
    let args = json!({"meshes":["asset:mesh"],"output":"assets/nav.json","settings":{
        "areas":[{"id":1,"blocked":true}],
        "area_volumes":[{"area":1,"min":[4,-1,-1],"max":[6,1,11]}]}});
    let result = write(dir.path(), "navigation_bake", args);
    assert_eq!(result["ok"], true, "{result}");
    let query = |extra: serde_json::Value| {
        let mut args = json!({"path":"assets/nav.json","start":[2,0,5],"goal":[8,0,5]});
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        data(dir.path(), "navigation_query", args)
    };
    assert_eq!(query(json!({}))["status"], "unreachable");
    let included = query(json!({"filter":{"include":[1]}}));
    assert_eq!(included["status"], "reached", "{included}");
    assert_eq!(included["partial"], false);
    let partial = query(json!({"partial":true}));
    assert_eq!(partial["status"], "reached", "{partial}");
    assert_eq!(partial["partial"], true);
    assert_eq!(partial["links"], json!([]));
    assert!(
        partial["points"].as_array().unwrap().last().unwrap()[0]
            .as_f64()
            .unwrap()
            <= 4.0
    );
    let bad = query(json!({"filter":{"costs":[{"area":1,"cost":0}]}}));
    assert_eq!(bad["ok"], false, "{bad}");
}
#[test]
fn mcp_navigation_query_advertises_off_mesh_transition_fields() {
    let dir = nav_fixture();
    let replies = exchange(
        dir.path(),
        read_only(),
        &[modern(1, "tools/list", json!({}))],
    );
    let query = replies[0]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "navigation_query")
        .unwrap();
    let links = &query["outputSchema"]["properties"]["links"];
    assert_eq!(links["type"], "array");
    let item = &links["items"];
    let required = item["required"].as_array().unwrap();
    for (name, ty) in [
        ("link", "integer"),
        ("forward", "boolean"),
        ("entry_index", "integer"),
        ("exit_index", "integer"),
    ] {
        assert!(required.contains(&json!(name)));
        assert_eq!(item["properties"][name]["type"], ty);
    }
}

#[test]
fn mcp_query_identifies_the_jump_and_one_way_drop_in_path_order() {
    let dir = gap_and_ledge_fixture();
    let mesh = load_navmesh_file(dir.path(), "assets/nav.json".as_ref()).unwrap();
    let overlay = NavOverlay::new(&mesh);
    let query = |start: [i32; 3], goal: [i32; 3]| {
        data(
            dir.path(),
            "navigation_query",
            json!({"path":"assets/nav.json","start":start,"goal":goal}),
        )
    };
    let high = [1, 2, 2];
    let middle = [6, 2, 2];
    let low = [11, 0, 2];
    let both = query(high, low);
    assert_eq!(both["status"], "reached", "{both}");
    assert_eq!(both["partial"], false);
    let points: Vec<[f32; 3]> = serde_json::from_value(both["points"].clone()).unwrap();
    let links = both["links"].as_array().unwrap();
    assert_eq!(links.len(), 2);
    assert_transition(&overlay, &points, &links[0], true);
    assert_transition(&overlay, &points, &links[1], false);
    assert!(links[0]["exit_index"].as_u64().unwrap() <= links[1]["entry_index"].as_u64().unwrap());
    let reverse = query(middle, high);
    assert_eq!(reverse["status"], "reached", "{reverse}");
    let reverse_points: Vec<[f32; 3]> = serde_json::from_value(reverse["points"].clone()).unwrap();
    let reverse_links = reverse["links"].as_array().unwrap();
    assert_eq!(reverse_links.len(), 1);
    assert_transition(&overlay, &reverse_points, &reverse_links[0], true);
    assert_ne!(links[0]["forward"], reverse_links[0]["forward"]);
    let uphill = query(low, middle);
    assert_eq!(uphill["status"], "unreachable", "{uphill}");
    assert_eq!(uphill["links"], json!([]));
}

fn assert_transition(overlay: &NavOverlay, points: &[[f32; 3]], link: &Value, bidirectional: bool) {
    let id = serde_json::from_value(link["link"].clone()).unwrap();
    let native = overlay.link(id).unwrap();
    assert_eq!(native.desc.bidirectional, bidirectional);
    let entry: usize = serde_json::from_value(link["entry_index"].clone()).unwrap();
    let exit: usize = serde_json::from_value(link["exit_index"].clone()).unwrap();
    assert_eq!(exit, entry + 1);
    let forward = link["forward"].as_bool().unwrap();
    assert!(forward || bidirectional);
    let (from, to) = if forward {
        (native.start, native.end)
    } else {
        (native.end, native.start)
    };
    assert_eq!(points[entry], from.position);
    assert_eq!(points[exit], to.position);
}

fn gap_and_ledge_fixture() -> tempfile::TempDir {
    let dir = nav_fixture();
    let floor = |id: &str, position: [f32; 3], half_width: f32| {
        json!({"id":id, "name":id, "components":{
            "Transform":{"position":position},
            "custom":{"engine.PhysicsBody3D":{"version":1,"data":{
                "motion":"fixed","half_extents":[half_width,0.5,2]
            }}}
        }})
    };
    let path = dir.path().join("scenes/start.json");
    let mut scene: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    scene["entities"] = json!([
        floor("high", [1.5, 1.5, 2.], 1.5),
        floor("middle", [6., 1.5, 2.], 2.),
        floor("low", [10., -0.5, 2.], 2.)
    ]);
    fs::write(path, scene.to_string()).unwrap();
    let result = write(
        dir.path(),
        "navigation_bake",
        json!({"scene":true,"settings":{"cell_size":0.25,"agent_radius":0,"links":{}},
            "output":"assets/nav.json"}),
    );
    assert_eq!(result["ok"], true, "{result}");
    dir
}

#[test]
fn mcp_bakes_the_scene_and_requires_exactly_one_source() {
    let dir = nav_fixture();
    let scene_path = dir.path().join("scenes/start.json");
    let mut scene: serde_json::Value =
        serde_json::from_slice(&fs::read(&scene_path).unwrap()).unwrap();
    scene["entities"] = json!([
        {"id":"floor","name":"floor","components":{"Transform":{"position":[5,-0.5,5]},
            "custom":{"engine.PhysicsBody3D":{"version":1,"data":{"motion":"fixed","half_extents":[5,0.5,5]}}}}}
    ]);
    fs::write(&scene_path, scene.to_string()).unwrap();
    let result = write(
        dir.path(),
        "navigation_bake",
        json!({"scene":true,"output":"assets/nav.json"}),
    );
    assert_eq!(result["ok"], true, "{result}");
    assert!(result["polygons"].as_u64().unwrap() > 0);
    for args in [
        json!({"output":"assets/none.json"}),
        json!({"scene":true,"meshes":["asset:mesh"],"output":"assets/both.json"}),
    ] {
        assert_eq!(write(dir.path(), "navigation_bake", args)["ok"], false);
    }
}
#[test]
fn the_mcp_documentation_names_the_scene_bake_of_navigation_bake() {
    let row = include_str!("../../../docs/mcp.md")
        .lines()
        .find(|line| line.starts_with("| `navigation_bake`"))
        .unwrap();
    assert!(row.contains("`scene: true`"), "{row}");
}
