use engine_project::{simulation::AnimationGraphPlayer, *};
use glam::Vec3;
use serde_json::{Value, json};
use std::fs;

// 0 pelvis; 1..3 left arm; 4..6 left leg; 7 head.
const NODES: [&str; 8] = [
    "pelvis", "shoulder", "elbow", "hand", "hip", "knee", "ankle", "head",
];
fn write(path: impl AsRef<std::path::Path>, value: Value) {
    fs::write(path, serde_json::to_vec(&value).unwrap()).unwrap();
}
/// A humanoid posed by `params`, with any extra scene entities and player components.
fn fixture(params: Value, variables: Value, extra: Vec<Value>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path().join("rig.gltf"),
        json!({"asset":{"version":"2.0"},"nodes":[
            {"translation":[0,1,0],"children":[1,4,7]},
            {"translation":[-0.2,0.5,0],"children":[2]},
            {"translation":[-0.3,0,-0.05],"children":[3]},
            {"translation":[-0.3,0,0.05]},
            {"translation":[-0.2,0,0],"children":[5]},
            {"translation":[0,-0.45,0.1],"children":[6]},
            {"translation":[0,-0.45,-0.1]},
            {"translation":[0,0.7,0]}
        ],"skins":[{"joints":[0]}],"scenes":[{"nodes":[0]}],"scene":0}),
    );
    let scene = engine_assets::import_gltf(
        dir.path(),
        std::path::Path::new("rig.gltf"),
        &engine_assets::ImportLimits::default(),
    )
    .unwrap();
    let mut entities: Vec<Value> = scene
        .nodes
        .iter()
        .enumerate()
        .map(|(i, node)| {
            json!({"id":NODES[i],"name":NODES[i],"parent":node.parent.map(|p| NODES[p]),
                "components":{"Transform":{"position":node.transform.translation}}})
        })
        .collect();
    entities.extend(extra);
    let model = model_import::ModelDocument {
        version: 1,
        scene,
        node_entities: NODES.map(str::to_owned).to_vec(),
    };
    fs::write(
        dir.path().join("model.json"),
        serde_json::to_vec(&model).unwrap(),
    )
    .unwrap();
    write(
        dir.path().join("scene.json"),
        json!({"schema":1,"scene_id":"main","entities":entities}),
    );
    write(
        dir.path().join("clip.json"),
        json!({"version":1,"duration":1,"joints":8,"tracks":[]}),
    );
    write(
        dir.path().join("graph.json"),
        json!({"version":1,"kind":"animation","nodes":[
            {"id":"clip","node_type":"clip","params":{"clip":"clip"}},
            {"id":"body","node_type":"humanoid_ik","params":params},
            {"id":"out","node_type":"output"}],
            "edges":[{"from":{"node":"clip","port":"pose"},"to":{"node":"body","port":"input"}},
                {"from":{"node":"body","port":"pose"},"to":{"node":"out","port":"pose"}}],
            "variables":variables}),
    );
    write(
        dir.path().join("project.json"),
        json!({"schema":1,"name":"humanoid","startup_scene":"scene.json","assets":[
            {"id":"rig","kind":"model","path":"model.json"},
            {"id":"graph","kind":"graph","path":"graph.json"},
            {"id":"clip","kind":"animation","path":"clip.json"}]}),
    );
    dir
}
fn player_entity(extra: Value) -> Value {
    let mut custom = json!({"engine.AnimationGraphPlayer":{"version":1,
        "data":{"graph":"graph","rig":"rig","bindings":NODES}}});
    for (name, component) in extra.as_object().unwrap() {
        custom[name] = component.clone();
    }
    json!({"id":"player","name":"player","components":{"Transform":{"position":[0,0,0]},"custom":custom}})
}
fn position(runtime: &Runtime, name: &str) -> Vec3 {
    let entity = runtime.entity(name).unwrap();
    Vec3::from(
        world_transform(runtime.app().world(), entity)
            .unwrap()
            .position(),
    )
}
fn close(a: Vec3, b: Vec3) {
    assert!(a.distance(b) < 5e-3, "{a} != {b}");
}
#[test]
fn grounding_traces_physics_colliders_and_places_the_foot_on_them() {
    // A static floor whose top lies 0.15 below the model's ground plane.
    let floor = json!({"id":"floor","name":"floor","components":{
        "Transform":{"position":[0,-0.65,0]},
        "custom":{"engine.PhysicsBody3D":{"version":1,"data":{
            "motion":"fixed","half_extents":[5,0.5,5]}}}}});
    let dir = fixture(
        json!({"definition":{"pelvis":0,"left_foot":[4,5,6]},"grounding":{}}),
        json!([]),
        vec![floor, player_entity(json!({}))],
    );
    let mut runtime =
        Runtime::new(Project::load(dir.path().join("project.json")).unwrap()).unwrap();
    runtime.start().unwrap();
    for _ in 0..6 {
        runtime.tick(0.02, InputSnapshot::default()).unwrap();
    }
    close(position(&runtime, "pelvis"), Vec3::new(0., 0.85, 0.));
    close(position(&runtime, "ankle"), Vec3::new(-0.2, -0.05, 0.));
}
#[test]
fn grounding_hits_the_floor_in_the_first_update() {
    let floor = json!({"id":"floor","name":"floor","components":{
        "Transform":{"position":[0,-0.65,0]},
        "custom":{"engine.PhysicsBody3D":{"version":1,"data":{
            "motion":"fixed","half_extents":[5,0.5,5]}}}}});
    let dir = fixture(
        json!({"definition":{"pelvis":0,"left_foot":[4,5,6]},"grounding":{}}),
        json!([]),
        vec![floor, player_entity(json!({}))],
    );
    let mut runtime =
        Runtime::new(Project::load(dir.path().join("project.json")).unwrap()).unwrap();
    runtime.start().unwrap();
    runtime.tick(0.02, InputSnapshot::default()).unwrap();
    close(position(&runtime, "pelvis"), Vec3::new(0., 0.85, 0.));
    close(position(&runtime, "ankle"), Vec3::new(-0.2, -0.05, 0.));
}
#[cfg(feature = "text-scripting")]
#[test]
fn a_text_script_sets_hand_foot_hint_and_gaze_goals_through_component_set() {
    let goal = |name: &str| json!({"position":format!("{name}_at"),"hint":format!("{name}_hint")});
    let params = json!({"definition":{"pelvis":0,"head":7,"left_hand":[1,2,3],"left_foot":[4,5,6]},
        "goals":{"left_hand":goal("hand"),"left_foot":goal("foot")},
        "gaze":{"target":"look"}});
    let variables = json!([
        {"name":"hand_at","type":"vec3","default":[-0.8,1.5,0]},
        {"name":"hand_hint","type":"vec3","default":[-0.5,1.5,-1]},
        {"name":"foot_at","type":"vec3","default":[-0.2,0.1,0]},
        {"name":"foot_hint","type":"vec3","default":[-0.2,0.5,1]},
        {"name":"look","type":"vec3","default":[0,1.7,5]}
    ]);
    let script = json!({"engine.TextScript":{"version":1,"data":{"script":"goals",
        "capabilities":{"write":["engine.AnimationGraphPlayer"]}}}});
    let dir = fixture(params, variables, vec![player_entity(script)]);
    fs::write(
        dir.path().join("goals.rhai"),
        r#"
            fn on_start() {
                engine::component_set("engine.AnimationGraphPlayer", "parameters", #{
                    hand_at: [-0.5, 1.3, 0.3], hand_hint: [-0.5, 0.5, 0.0],
                    foot_at: [-0.2, 0.4, 0.2], foot_hint: [-0.6, 0.7, 1.0],
                    look: [3.0, 1.7, 3.0]
                });
            }
        "#,
    )
    .unwrap();
    let path = dir.path().join("project.json");
    let mut project: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    project["assets"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"goals","kind":"text_script","path":"goals.rhai"}));
    write(&path, project);
    let mut runtime = Runtime::new(Project::load(path).unwrap()).unwrap();
    runtime.start().unwrap();
    for _ in 0..3 {
        runtime.tick(0.02, InputSnapshot::default()).unwrap();
    }
    let id = runtime.entity("player").unwrap();
    let parameters = &runtime
        .app()
        .world()
        .get::<AnimationGraphPlayer>(id)
        .unwrap()
        .parameters;
    assert_eq!(parameters.len(), 5);
    close(position(&runtime, "hand"), Vec3::new(-0.5, 1.3, 0.3));
    close(position(&runtime, "ankle"), Vec3::new(-0.2, 0.4, 0.2));
    assert!(position(&runtime, "knee").x < -0.25);
    assert!(position(&runtime, "elbow").y < 1.4);
    let head = runtime.entity("head").unwrap();
    let rotation = world_transform(runtime.app().world(), head).unwrap().matrix;
    let forward = glam::Mat4::from_cols_array_2d(&rotation).transform_vector3(Vec3::Z);
    close(
        forward.normalize(),
        (Vec3::new(3., 1.7, 3.) - position(&runtime, "head")).normalize(),
    );
}

#[test]
fn a_spring_chain_lags_when_the_entity_that_carries_the_rig_moves_in_the_world() {
    let body = json!({"id":"body","name":"body","components":{"Transform":{"position":[0,0,0]}}});
    let dir = fixture(
        json!({"definition":{}}),
        json!([]),
        vec![body, player_entity(json!({}))],
    );
    write(
        dir.path().join("graph.json"),
        json!({"version":1,"kind":"animation","nodes":[
            {"id":"clip","node_type":"clip","params":{"clip":"clip"}},
            {"id":"tail","node_type":"spring_chain","params":{"joints":[4,5,6]}},
            {"id":"out","node_type":"output"}],
            "edges":[{"from":{"node":"clip","port":"pose"},"to":{"node":"tail","port":"input"}},
                {"from":{"node":"tail","port":"pose"},"to":{"node":"out","port":"pose"}}],
            "variables":[]}),
    );
    // Hang the rig below a body entity, which gameplay moves.
    let path = dir.path().join("scene.json");
    let mut scene: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    scene["entities"][0]["parent"] = json!("body");
    write(&path, scene);
    let mut runtime =
        Runtime::new(Project::load(dir.path().join("project.json")).unwrap()).unwrap();
    runtime.start().unwrap();
    for _ in 0..3 {
        runtime.tick(0.02, InputSnapshot::default()).unwrap();
    }
    let trail = |runtime: &Runtime| position(runtime, "ankle").x - position(runtime, "hip").x;
    assert!(trail(&runtime).abs() < 0.02);
    let body = runtime.entity("body").unwrap();
    runtime
        .app_mut()
        .world_mut()
        .get_mut::<Transform>(body)
        .unwrap()
        .position[0] = 0.4;
    runtime.tick(0.02, InputSnapshot::default()).unwrap();
    assert!(trail(&runtime) < -0.1, "{}", trail(&runtime));
}

fn rebase_pose(spring: bool, anchor: Option<&str>, offsets: [f64; 2]) -> Vec<Vec3> {
    let body = json!({"id":"body","name":"body","components":{"Transform":{"position":[0,0,0]}}});
    let dir = fixture(
        json!({"definition":{"pelvis":0,"left_foot":[4,5,6]},"grounding":{"left_lock":"plant"}}),
        json!([{"name":"plant","type":"bool","default":true}]),
        vec![body, player_entity(json!({}))],
    );
    if spring {
        let path = dir.path().join("graph.json");
        let mut graph: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        graph["nodes"][1]["node_type"] = json!("spring_chain");
        graph["nodes"][1]["params"] = json!({"joints":[4,5,6]});
        write(path, graph);
    }
    let path = dir.path().join("scene.json");
    let mut scene: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    scene["entities"][0]["parent"] = json!(anchor);
    write(path, scene);
    let mut runtime =
        Runtime::new(Project::load(dir.path().join("project.json")).unwrap()).unwrap();
    runtime.start().unwrap();
    runtime.tick(0.02, InputSnapshot::default()).unwrap();
    let body = runtime.entity("body").unwrap();
    runtime
        .app_mut()
        .world_mut()
        .get_mut::<Transform>(body)
        .unwrap()
        .position[0] = 0.1;
    runtime.tick(0.02, InputSnapshot::default()).unwrap();
    let mut samples = Vec::new();
    for x in offsets {
        engine_project::world::coordinates::rebase_now(runtime.app_mut().world_mut(), [x, 0., 0.])
            .unwrap();
        for _ in 0..3 {
            runtime.tick(0.02, InputSnapshot::default()).unwrap();
            for joint in ["pelvis", "ankle"] {
                samples.push(position(&runtime, joint) + Vec3::X * x as f32);
            }
        }
    }
    samples
}

#[test]
fn origin_shifts_preserve_a_locked_foot_and_a_moving_spring() {
    for spring in [false, true] {
        let control = rebase_pose(spring, Some("body"), [0., 0.]);
        let shifted = rebase_pose(spring, Some("body"), [0.0625, 128.]);
        for (a, b) in control.into_iter().zip(shifted) {
            close(a, b);
        }
    }
}

#[test]
fn origin_shifts_preserve_unparented_rig_roots_and_ankles() {
    for spring in [false, true] {
        let control = rebase_pose(spring, None, [0., 0.]);
        let shifted = rebase_pose(spring, None, [128., -64.]);
        for (a, b) in control.into_iter().zip(shifted) {
            close(a, b);
        }
    }
}
