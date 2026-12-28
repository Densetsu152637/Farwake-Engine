use bevy_ecs::prelude::*;
use engine_assets::*;
#[cfg(feature = "text-scripting")]
use engine_project::Result;
use engine_project::{
    simulation::{self, AnimationGraphPlayer},
    *,
};
use serde_json::{Value, json};
use std::fs;
fn write(path: impl AsRef<std::path::Path>, value: Value) {
    fs::write(path, serde_json::to_vec(&value).unwrap()).unwrap();
}
fn edge(source: &str, target: &str, port: &str) -> Value {
    json!({"from":{"node":source,"port":"pose"},"to":{"node":target,"port":port}})
}
fn graph() -> Value {
    json!({"version":1,"kind":"animation","nodes":[
    {"id":"a","node_type":"clip","params":{"clip":"a"}},
    {"id":"b","node_type":"clip","params":{"clip":"b"}},
    {"id":"mix","node_type":"blend1d","params":{"parameter":"weight","positions":[0,1]}},
    {"id":"out","node_type":"output"}],"edges":[edge("a","mix","samples"),edge("b","mix","samples"),edge("mix","out","pose")],"variables":[{"name":"weight","type":"float","default":0}]})
}
fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path().join("rig.gltf"),
        json!({"asset":{"version":"2.0"},"nodes":[{},{}],"skins":[{"joints":[0]}],"scenes":[{"nodes":[0,1]}],"scene":0}),
    );
    let mut scene = import_gltf(
        dir.path(),
        std::path::Path::new("rig.gltf"),
        &ImportLimits::default(),
    )
    .unwrap();
    scene.meshes.push(ImportedMesh {
        name: None,
        primitives: vec![ImportedPrimitive {
            vertices: [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]]
                .into_iter()
                .map(|position| ImportedVertex {
                    position,
                    normal: Some([0., 0., 1.]),
                    tangent: None,
                    uv0: Some([0.25, 0.75]),
                    uv1: None,
                    color: None,
                    joints: Some([0; 4]),
                    weights: Some([1., 0., 0., 0.]),
                })
                .collect(),
            indices: vec![0, 1, 2],
            material: None,
        }],
    });
    scene.nodes[1].mesh = Some(0);
    scene.nodes[1].skin = Some(0);
    let model = model_import::ModelDocument {
        version: 1,
        scene,
        node_entities: vec!["bone".into(), "mesh".into()],
    };
    fs::write(
        dir.path().join("model.json"),
        serde_json::to_vec(&model).unwrap(),
    )
    .unwrap();
    let entities = json!([
        {"id":"bone","name":"bone","components":{"Transform":{"position":[0,0,0]}}},
        {"id":"mesh","name":"mesh","components":{"Transform":{"position":[0,0,0]}}},
        {"id":"primitive","name":"primitive","parent":"mesh","components":{"Transform":{"position":[0,0,0]},"MeshRenderer":{"mesh":"triangle"},"custom":{"engine.SkinBinding":{"version":1,"data":{"model":"rig","mesh_node":1,"primitive":0,"bindings":["bone","mesh"]}}}}},
        {"id":"player","name":"player","components":{"Transform":{"position":[0,0,0]},"custom":{"engine.AnimationGraphPlayer":{"version":1,"data":{"graph":"graph","bindings":["bone","mesh"],"parameters":{"weight":0.25}}}}}}
    ]);
    write(
        dir.path().join("scene.json"),
        json!({"schema":1,"scene_id":"main","entities":entities}),
    );
    write(
        dir.path().join("prefab.json"),
        json!({"schema":1,"scene_id":"prefab","entities":entities}),
    );
    write(dir.path().join("graph.json"), graph());
    for (id, value) in [("a", 0.), ("b", 10.)] {
        write(
            dir.path().join(format!("{id}.json")),
            json!({"version":1,"duration":1,"joints":2,"tracks":[{"joint":0,"translation":{"times":[0,1],"values":[[value,0,0],[value,0,0]]}}]}),
        );
    }
    fs::write(
        dir.path().join("triangle.cgmesh"),
        "CGMESH 1\nvertex 0 0 0 0 0\nvertex 1 0 0 1 0\nvertex 0 1 0 0 1\n",
    )
    .unwrap();
    write(
        dir.path().join("project.json"),
        json!({"schema":1,"name":"graph-runtime","startup_scene":"scene.json","assets":[{"id":"rig","kind":"model","path":"model.json"},{"id":"graph","kind":"graph","path":"graph.json"},{"id":"a","kind":"animation","path":"a.json"},{"id":"b","kind":"animation","path":"b.json"},{"id":"prefab","kind":"prefab","path":"prefab.json"},{"id":"triangle","kind":"mesh","path":"triangle.cgmesh"}]}),
    );
    dir
}
fn runtime(dir: &tempfile::TempDir) -> Runtime {
    let mut runtime =
        Runtime::new(Project::load(dir.path().join("project.json")).unwrap()).unwrap();
    runtime.start().unwrap();
    runtime
}
fn vertex(runtime: &Runtime) -> f32 {
    let id = runtime.entity("primitive").unwrap();
    runtime
        .app()
        .world()
        .get::<GeometryOverride>(id)
        .unwrap()
        .0
        .vertices[0]
        .position[0]
}
fn weight(runtime: &mut Runtime, value: f32) {
    let id = runtime.entity("player").unwrap();
    runtime
        .app_mut()
        .world_mut()
        .get_mut::<AnimationGraphPlayer>(id)
        .unwrap()
        .parameters
        .insert("weight".into(), json!(value));
}
#[test]
fn authored_graph_blend_deforms_real_skin_and_parameter_changes_keep_clip_state() {
    let dir = fixture();
    let mut runtime = runtime(&dir);
    assert!((vertex(&runtime) - 2.5).abs() < 1e-4);
    weight(&mut runtime, 0.75);
    runtime.tick(0.02, InputSnapshot::default()).unwrap();
    assert!((vertex(&runtime) - 7.5).abs() < 1e-4);
    let bone = runtime.entity("bone").unwrap();
    assert_eq!(
        runtime
            .app()
            .world()
            .get::<Transform>(bone)
            .unwrap()
            .position,
        [7.5, 0., 0.]
    );
    let frame = runtime.extract_frame().unwrap();
    let draw = frame
        .draws
        .iter()
        .find(|d| d.id == "mesh:primitive")
        .unwrap();
    assert!((draw.mesh.vertices[0].position[0] - 7.5).abs() < 1e-4);
    let primitive = runtime.entity("primitive").unwrap();
    assert_eq!(
        runtime
            .app()
            .world()
            .get::<GeometryOverride>(primitive)
            .unwrap()
            .0
            .vertices[0]
            .uv,
        [0.25, 0.75]
    );
}
#[test]
fn graph_assets_validate_clips_semantics_and_parameter_types_before_pose_changes() {
    let dir = fixture();
    let mut bad = graph();
    bad["nodes"][2]["params"]["positions"] = json!([0, 0]);
    write(dir.path().join("graph.json"), bad);
    assert!(Project::load(dir.path().join("project.json")).is_err());
    let mut bad = graph();
    bad["nodes"][0]["params"]["clip"] = json!("missing");
    write(dir.path().join("graph.json"), bad);
    assert!(Project::load(dir.path().join("project.json")).is_err());
    write(dir.path().join("graph.json"), graph());
    let mut runtime = runtime(&dir);
    let player = runtime.entity("player").unwrap();
    runtime
        .app_mut()
        .world_mut()
        .get_mut::<AnimationGraphPlayer>(player)
        .unwrap()
        .parameters
        .insert("weight".into(), json!(true));
    assert!(runtime.tick(0.02, InputSnapshot::default()).is_err());
    assert!((vertex(&runtime) - 2.5).abs() < 1e-4);
}
#[test]
fn graph_pose_authority_rejects_clip_physics_and_other_graph_writers() {
    let dir = fixture();
    let mut first = runtime(&dir);
    let player = first.entity("player").unwrap();
    first
        .app_mut()
        .world_mut()
        .entity_mut(player)
        .insert(simulation::AnimationPlayer {
            clip: "a".into(),
            bindings: vec!["bone".into(), "mesh".into()],
            ..Default::default()
        });
    assert!(first.tick(0.02, InputSnapshot::default()).is_err());
    let mut second = runtime(&dir);
    let bone = second.entity("bone").unwrap();
    second
        .app_mut()
        .world_mut()
        .entity_mut(bone)
        .insert(simulation::PhysicsBody3D::default());
    assert!(second.tick(0.02, InputSnapshot::default()).is_err());
    let mut third = runtime(&dir);
    let mesh = third.entity("mesh").unwrap();
    third
        .app_mut()
        .world_mut()
        .entity_mut(mesh)
        .insert(AnimationGraphPlayer {
            graph: "graph".into(),
            bindings: vec!["bone".into(), "mesh".into()],
            ..Default::default()
        });
    assert!(third.tick(0.02, InputSnapshot::default()).is_err());
}
#[test]
fn prefab_graph_bindings_are_remapped_and_both_instances_deform_independently() {
    let dir = fixture();
    let mut document = SceneDocument::new(Project::load(dir.path().join("project.json")).unwrap());
    let revision = document.revision().to_owned();
    document
        .apply(
            EditOperation::InstantiatePrefab {
                asset: "prefab".into(),
                prefix: "copy:".into(),
                parent: None,
            },
            &revision,
        )
        .unwrap();
    let player = document
        .snapshot()
        .entities
        .iter()
        .find(|e| e.id == "copy:player")
        .unwrap();
    assert_eq!(
        player.components.custom["engine.AnimationGraphPlayer"].data["bindings"],
        json!(["copy:bone", "copy:mesh"])
    );
    let revision = document.revision().to_owned();
    let mut runtime = Runtime::new(document.begin_play(&revision).unwrap()).unwrap();
    runtime.start().unwrap();
    let id = runtime.entity("copy:primitive").unwrap();
    assert!(
        (runtime
            .app()
            .world()
            .get::<GeometryOverride>(id)
            .unwrap()
            .0
            .vertices[0]
            .position[0]
            - 2.5)
            .abs()
            < 1e-4
    );
}
#[test]
fn animated_ragdoll_consumes_graph_pose_before_skinning_including_substep_frames() {
    let dir = fixture();
    let mut runtime = runtime(&dir);
    let owner = runtime.entity("player").unwrap();
    runtime
        .app_mut()
        .world_mut()
        .entity_mut(owner)
        .insert(simulation::physics::Ragdoll {
            bones: vec![simulation::physics::RagdollBone {
                bone: "bone".into(),
                ..Default::default()
            }],
            ..Default::default()
        });
    weight(&mut runtime, 0.8);
    runtime.tick(0.02, InputSnapshot::default()).unwrap();
    assert!((vertex(&runtime) - 8.).abs() < 1e-3);
    weight(&mut runtime, 0.6);
    runtime.tick(0.001, InputSnapshot::default()).unwrap();
    assert!((vertex(&runtime) - 6.).abs() < 1e-3);
}
#[test]
fn changing_parameters_preserves_continuous_graph_clip_clocks() {
    let dir = fixture();
    for (id, value) in [("a", 0.), ("b", 10.)] {
        write(
            dir.path().join(format!("{id}.json")),
            json!({"version":1,"duration":1,"joints":2,"tracks":[{"joint":0,"translation":{"times":[0,1],"values":[[value,0,0],[value+2.,0,0]]}}]}),
        );
    }
    let mut runtime = runtime(&dir);
    runtime.tick(0.2, InputSnapshot::default()).unwrap();
    assert!((vertex(&runtime) - 2.9).abs() < 1e-4);
    weight(&mut runtime, 0.75);
    runtime.tick(0.1, InputSnapshot::default()).unwrap();
    assert!((vertex(&runtime) - 8.1).abs() < 1e-4);
}
#[test]
fn remote_network_replicas_cannot_own_graphs_or_be_graph_targets() {
    use engine_project::networking::{NetworkReplica, ReplicaAuthority};
    let dir = fixture();
    for name in ["player", "bone"] {
        let mut runtime = runtime(&dir);
        let entity = runtime.entity(name).unwrap();
        runtime
            .app_mut()
            .world_mut()
            .entity_mut(entity)
            .insert(NetworkReplica {
                authority: ReplicaAuthority::Remote,
            });
        let error = runtime.tick(0.02, InputSnapshot::default()).unwrap_err();
        assert!(
            error.to_string().contains("Remote replica")
                || error.to_string().contains("remote network pose authority"),
            "{error}"
        );
        assert!((vertex(&runtime) - 2.5).abs() < 1e-4);
    }
}

/// Rewrites one of the fixture's JSON files.
fn patch(dir: &tempfile::TempDir, file: &str, edit: impl FnOnce(&mut Value)) {
    let path = dir.path().join(file);
    let mut value: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    edit(&mut value);
    write(path, value);
}
fn switching_graph(state_events: bool, transitions: Value, variable: &str) -> Value {
    json!({"version":1,"kind":"animation","nodes":[
    {"id":"a","node_type":"clip","params":{"clip":"a"}},
    {"id":"b","node_type":"clip","params":{"clip":"b"}},
    {"id":"machine","node_type":"state_machine","params":{"states":["idle","walk"],"initial":"idle","state_events":state_events,"transitions":transitions}},
    {"id":"out","node_type":"output"}],"edges":[edge("a","machine","states"),edge("b","machine","states"),edge("machine","out","pose")],"variables":[{"name":variable,"type":"bool","default":false}]})
}
fn bone_x(runtime: &Runtime, name: &str) -> f32 {
    let bone = runtime.entity(name).unwrap();
    runtime
        .app()
        .world()
        .get::<Transform>(bone)
        .unwrap()
        .position[0]
}
fn set_graph_parameter(runtime: &mut Runtime, name: &str, value: Value) {
    let id = runtime.entity("player").unwrap();
    runtime
        .app_mut()
        .world_mut()
        .get_mut::<AnimationGraphPlayer>(id)
        .unwrap()
        .parameters
        .insert(name.into(), value);
}
fn tick(runtime: &mut Runtime, dt: f32) {
    runtime.tick(dt, InputSnapshot::default()).unwrap();
}

fn two_reporting_players() -> (tempfile::TempDir, Runtime) {
    let dir = fixture();
    write(
        dir.path().join("graph.json"),
        switching_graph(
            true,
            json!([{"from":"idle","to":"walk","duration":0,"parameter":"go","op":"eq","value":true}]),
            "go",
        ),
    );
    patch(&dir, "scene.json", |scene| {
        let entities = scene["entities"].as_array_mut().unwrap();
        entities[3]["components"]["custom"]["engine.AnimationGraphPlayer"]["data"]["parameters"] =
            json!({});
        for name in ["bone2", "mesh2", "walker"] {
            entities.push(
                json!({"id":name,"name":name,"components":{"Transform":{"position":[0,0,0]}}}),
            );
        }
        entities.push(json!({"id":"other","name":"other","components":{"Transform":{"position":[0,0,0]},"custom":{"engine.AnimationGraphPlayer":{"version":1,"data":{"graph":"graph","bindings":["bone2","mesh2"]}}}}}));
    });
    let runtime = runtime(&dir);
    (dir, runtime)
}

#[test]
fn state_update_pressure_preserves_transitions_navigation_and_skinning() {
    let (_dir, mut runtime) = two_reporting_players();
    runtime.app_mut().world_mut().insert_resource(EventLimits {
        queued: 2,
        ..Default::default()
    });
    tick(&mut runtime, 0.1);
    set_graph_parameter(&mut runtime, "go", json!(true));
    tick(&mut runtime, 0.1);
    let entered = runtime.delivered_events();
    assert_eq!(entered.len(), 2);
    assert!(entered.iter().all(|e| e.name == "animation.state.enter"));
    assert_ne!(entered[0].target, entered[1].target);
    assert!((vertex(&runtime) - 10.).abs() < 1e-4);

    let walker = runtime.entity("walker").unwrap();
    let world = runtime.app_mut().world_mut();
    world.resource_mut::<EventLimits>().queued = 1;
    world
        .entity_mut(walker)
        .insert(simulation::NavigationAgent {
            waypoints: vec![[0.05, 0., 0.]],
            ..Default::default()
        });
    tick(&mut runtime, 0.1);
    let changed = runtime.delivered_events();
    assert_eq!(changed.len(), 2);
    assert_eq!(changed[0].name, "animation.state.exit");
    assert_eq!(changed[0].payload["state"], "idle");
    assert_eq!(changed[1].name, "animation.state.enter");
    assert_eq!(changed[1].payload["state"], "walk");
    tick(&mut runtime, 0.1);
    let arrived = runtime.delivered_events();
    assert_eq!(arrived.len(), 1);
    assert_eq!(arrived[0].name, "navigation.arrived");
    assert_eq!(arrived[0].target.as_deref(), Some("walker"));
    tick(&mut runtime, 0.1);
    let remaining = runtime.delivered_events();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].name, "animation.state.update");
    // Three ticks with no spare slots, then two ticks with one slot for two updates.
    assert_eq!(
        simulation::dropped_animation_state_updates(runtime.app().world()),
        8
    );
}

#[test]
fn state_update_pressure_counts_a_full_queue_and_resets_with_the_scene() {
    let (_dir, mut runtime) = two_reporting_players();
    tick(&mut runtime, 0.1);
    let world = runtime.app_mut().world_mut();
    assert_eq!(simulation::dropped_animation_state_updates(world), 0);
    world.insert_resource(EventLimits {
        queued: 0,
        ..Default::default()
    });
    tick(&mut runtime, 0.1);
    tick(&mut runtime, 0.1);
    assert!(runtime.delivered_events().is_empty());
    let world = runtime.app_mut().world_mut();
    assert_eq!(simulation::dropped_animation_state_updates(world), 4);
    simulation::reset(world).unwrap();
    assert_eq!(simulation::dropped_animation_state_updates(world), 0);
}

#[test]
fn state_update_pressure_does_not_hide_required_event_or_payload_errors() {
    let (_dir, mut runtime) = two_reporting_players();
    runtime.app_mut().world_mut().insert_resource(EventLimits {
        queued: 1,
        ..Default::default()
    });
    let error = simulation::step(runtime.app_mut().world_mut(), 0.1).unwrap_err();
    assert_eq!(error.diagnostics[0].code, "event.capacity");

    let (_dir, mut runtime) = two_reporting_players();
    tick(&mut runtime, 0.1);
    runtime.app_mut().world_mut().insert_resource(EventLimits {
        payload_bytes: 1,
        ..Default::default()
    });
    let error = simulation::step(runtime.app_mut().world_mut(), 0.1).unwrap_err();
    assert_eq!(error.diagnostics[0].code, "event.invalid");
}

#[cfg(feature = "text-scripting")]
#[derive(Resource, Default)]
struct Seen(Vec<(String, String)>);
#[cfg(feature = "text-scripting")]
fn record_seen(world: &mut World, _: Entity, event: &EngineEvent) -> Result<()> {
    let text = |key: &str| event.payload[key].as_str().unwrap().to_owned();
    let seen = (text("kind"), text("at"));
    world.resource_mut::<Seen>().0.push(seen);
    Ok(())
}
/// A started runtime whose graph player reports its state events to `record_seen` through a
/// script, with `parameters` authored in the scene.
#[cfg(feature = "text-scripting")]
fn scripted_state_events(parameters: Value) -> (tempfile::TempDir, Runtime) {
    let dir = fixture();
    write(
        dir.path().join("graph.json"),
        switching_graph(
            true,
            json!([{"from":"idle","to":"walk","duration":0,"parameter":"go","op":"eq","value":true}]),
            "go",
        ),
    );
    fs::write(
        dir.path().join("states.rhai"),
        r#"
            const events = ["animation.state.enter", "animation.state.update", "animation.state.exit"];
            fn on_event(name, payload, source) {
                engine::emit("game.seen", #{ kind: name, at: payload.state }, engine::self());
            }
        "#,
    )
    .unwrap();
    patch(&dir, "project.json", |project| {
        project["assets"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":"states","kind":"text_script","path":"states.rhai"}));
    });
    patch(&dir, "scene.json", |scene| {
        let player = &mut scene["entities"][3]["components"];
        player["custom"]["engine.AnimationGraphPlayer"]["data"]["parameters"] = parameters;
        player["custom"]["engine.TextScript"] = json!({"version":1,"data":{"script":"states"}});
        player["EventBindings"] =
            json!({"bindings":[{"event":"game.seen","handler":"record_seen"}]});
    });
    let mut runtime =
        Runtime::new(Project::load(dir.path().join("project.json")).unwrap()).unwrap();
    runtime
        .app_mut()
        .world_mut()
        .insert_resource(Seen::default());
    register_event_handler(runtime.app_mut(), "record_seen", record_seen).unwrap();
    runtime.start().unwrap();
    (dir, runtime)
}
/// The entered and left states the script saw, in order.
#[cfg(feature = "text-scripting")]
fn state_changes(seen: &[(String, String)]) -> Vec<(&str, &str)> {
    seen.iter()
        .filter(|(kind, _)| kind != "animation.state.update")
        .map(|(kind, at)| (kind.as_str(), at.as_str()))
        .collect()
}
#[cfg(feature = "text-scripting")]
#[test]
fn a_transition_taken_at_load_delivers_the_exit_of_the_initial_state() {
    let (_dir, mut runtime) = scripted_state_events(json!({"go":true}));
    for _ in 0..3 {
        tick(&mut runtime, 0.1);
    }
    assert_eq!(
        state_changes(&runtime.app().world().resource::<Seen>().0),
        [
            ("animation.state.enter", "idle"),
            ("animation.state.exit", "idle"),
            ("animation.state.enter", "walk"),
        ]
    );
}
#[cfg(feature = "text-scripting")]
#[test]
fn graph_state_enter_update_and_exit_events_reach_a_script_handler() {
    let (_dir, mut runtime) = scripted_state_events(json!({}));
    for _ in 0..3 {
        tick(&mut runtime, 0.1);
    }
    set_graph_parameter(&mut runtime, "go", json!(true));
    for _ in 0..4 {
        tick(&mut runtime, 0.1);
    }
    let seen = &runtime.app().world().resource::<Seen>().0;
    assert_eq!(
        state_changes(seen),
        [
            ("animation.state.enter", "idle"),
            ("animation.state.exit", "idle"),
            ("animation.state.enter", "walk"),
        ]
    );
    for state in ["idle", "walk"] {
        assert!(
            seen.iter()
                .any(|(kind, at)| kind == "animation.state.update" && at == state),
            "{state}: {seen:?}"
        );
    }
}
#[test]
fn a_consumed_graph_trigger_is_cleared_in_the_player_component() {
    let dir = fixture();
    write(
        dir.path().join("graph.json"),
        switching_graph(
            false,
            json!([
                {"from":"idle","to":"walk","duration":0,"condition":{"trigger":"jump"}},
                {"from":"walk","to":"idle","duration":0,"exit_time":0.1}
            ]),
            "jump",
        ),
    );
    patch(&dir, "scene.json", |scene| {
        scene["entities"][3]["components"]["custom"]["engine.AnimationGraphPlayer"]["data"]["parameters"] =
            json!({});
    });
    let mut runtime = runtime(&dir);
    set_graph_parameter(&mut runtime, "jump", json!(true));
    tick(&mut runtime, 0.1);
    assert_eq!(bone_x(&runtime, "bone"), 10.);
    let id = runtime.entity("player").unwrap();
    let player = runtime
        .app()
        .world()
        .get::<AnimationGraphPlayer>(id)
        .unwrap();
    assert_eq!(player.parameters["jump"], json!(false));
    for _ in 0..3 {
        tick(&mut runtime, 0.1);
    }
    assert_eq!(bone_x(&runtime, "bone"), 0.);
}
#[test]
fn clip_override_rebind_keeps_the_authored_rest_pose_for_unkeyed_joints() {
    let dir = fixture();
    patch(&dir, "a.json", |a| a["tracks"] = json!([]));
    let mut runtime = runtime(&dir);
    weight(&mut runtime, 1.);
    tick(&mut runtime, 0.1);
    assert_eq!(bone_x(&runtime, "bone"), 10.);
    let owner = runtime.entity("player").unwrap();
    runtime
        .app_mut()
        .world_mut()
        .get_mut::<AnimationGraphPlayer>(owner)
        .unwrap()
        .clips
        .insert("b".into(), "a".into());
    tick(&mut runtime, 0.1);
    assert_eq!(bone_x(&runtime, "bone"), 0.);
}

#[test]
fn clip_only_graphs_ignore_their_parents_small_world_scale() {
    for rigged in [false, true] {
        let dir = fixture();
        patch(&dir, "scene.json", |scene| {
            let entities = scene["entities"].as_array_mut().unwrap();
            entities[0]["parent"] = json!("anchor");
            entities[1]["parent"] = json!("anchor");
            entities[2]["components"]["custom"] = json!({});
            if rigged {
                entities[3]["components"]["custom"]["engine.AnimationGraphPlayer"]["data"]["rig"] =
                    json!("rig");
            }
            entities.push(json!({"id":"anchor","name":"anchor","components":{
                "Transform":{"position":[0,0,0],"scale":[0.00001,0.00001,0.00001]}
            }}));
        });
        let mut runtime = runtime(&dir);
        tick(&mut runtime, 0.1);
        assert_eq!(bone_x(&runtime, "bone"), 2.5);
    }
}
#[test]
fn per_player_clip_overrides_give_two_players_of_one_graph_different_clips() {
    let dir = fixture();
    write(
        dir.path().join("graph.json"),
        json!({"version":1,"kind":"animation","nodes":[
        {"id":"a","node_type":"clip","params":{"clip":"a"}},
        {"id":"out","node_type":"output"}],"edges":[edge("a","out","pose")],"variables":[]}),
    );
    patch(&dir, "scene.json", |scene| {
        let entities = scene["entities"].as_array_mut().unwrap();
        entities[3]["components"]["custom"]["engine.AnimationGraphPlayer"]["data"]["parameters"] =
            json!({});
        for name in ["bone2", "mesh2"] {
            entities.push(
                json!({"id":name,"name":name,"components":{"Transform":{"position":[0,0,0]}}}),
            );
        }
        entities.push(json!({"id":"other","name":"other","components":{"Transform":{"position":[0,0,0]},"custom":{"engine.AnimationGraphPlayer":{"version":1,"data":{"graph":"graph","bindings":["bone2","mesh2"],"clips":{"a":"b"}}}}}}));
    });
    let mut runtime = runtime(&dir);
    tick(&mut runtime, 0.1);
    assert_eq!(bone_x(&runtime, "bone"), 0.);
    assert_eq!(bone_x(&runtime, "bone2"), 10.);
    let id = runtime.entity("other").unwrap();
    runtime
        .app_mut()
        .world_mut()
        .get_mut::<AnimationGraphPlayer>(id)
        .unwrap()
        .clips
        .insert("missing".into(), "b".into());
    assert!(runtime.tick(0.1, InputSnapshot::default()).is_err());
}
/// Replaces the fixture's graph player with a clip player of clip `a`.
fn clip_player_fixture() -> tempfile::TempDir {
    let dir = fixture();
    write(
        dir.path().join("still.json"),
        json!({"version":1,"duration":1,"joints":2,"tracks":[]}),
    );
    patch(&dir, "project.json", |project| {
        project["assets"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":"still","kind":"animation","path":"still.json"}));
    });
    patch(&dir, "scene.json", |scene| {
        scene["entities"][3]["components"]["custom"] = json!({"engine.AnimationPlayer":{"version":1,"data":{"clip":"a","bindings":["bone","mesh"]}}});
    });
    dir
}
fn switch_clip(runtime: &mut Runtime, clip: &str, crossfade: f32) {
    let id = runtime.entity("player").unwrap();
    let mut player = runtime
        .app_mut()
        .world_mut()
        .get_mut::<simulation::AnimationPlayer>(id)
        .unwrap();
    player.clip = clip.into();
    player.crossfade = crossfade;
}
#[test]
fn animation_player_crossfade_blends_a_clip_change_and_defaults_to_zero() {
    assert_eq!(simulation::AnimationPlayer::default().crossfade, 0.);
    let dir = clip_player_fixture();
    let mut instant = runtime(&dir);
    tick(&mut instant, 0.25);
    let id = instant.entity("player").unwrap();
    instant
        .app_mut()
        .world_mut()
        .get_mut::<simulation::AnimationPlayer>(id)
        .unwrap()
        .clip = "b".into();
    tick(&mut instant, 0.25);
    assert_eq!(bone_x(&instant, "bone"), 10.);
    let mut faded = runtime(&dir);
    tick(&mut faded, 0.25);
    switch_clip(&mut faded, "b", 1.);
    for expected in [2.5, 5., 7.5, 10.] {
        tick(&mut faded, 0.25);
        assert!((bone_x(&faded, "bone") - expected).abs() < 1e-4);
    }
}
#[test]
fn animation_player_rest_pose_stays_authored_across_clip_switches() {
    let dir = clip_player_fixture();
    let mut runtime = runtime(&dir);
    for _ in 0..3 {
        switch_clip(&mut runtime, "b", 0.);
        tick(&mut runtime, 0.1);
        assert_eq!(bone_x(&runtime, "bone"), 10.);
        // A clip without tracks shows the rest pose, not the previous clip's pose.
        switch_clip(&mut runtime, "still", 0.);
        tick(&mut runtime, 0.1);
        assert_eq!(bone_x(&runtime, "bone"), 0.);
    }
}

/// Clip `b` (bone at x = 10) under one bone override of the skinned joint.
fn override_graph(params: Value) -> Value {
    json!({"version":1,"kind":"animation","nodes":[
    {"id":"b","node_type":"clip","params":{"clip":"b"}},
    {"id":"op","node_type":"bone_override","params":params},
    {"id":"out","node_type":"output"}],"edges":[edge("b","op","input"),edge("op","out","pose")],
    "variables":[{"name":"value","type":"vec3","default":[3,0,0]},{"name":"weight","type":"float","default":0}]})
}
/// Raises the override's weight at runtime and returns the skinned vertex before and after
/// the next tick.
fn override_skin(params: Value) -> (f32, f32) {
    let dir = fixture();
    write(dir.path().join("graph.json"), override_graph(params));
    patch(&dir, "scene.json", |scene| {
        scene["entities"][3]["components"]["custom"]["engine.AnimationGraphPlayer"]["data"]["parameters"] =
            json!({});
    });
    let mut runtime = runtime(&dir);
    let before = vertex(&runtime);
    set_graph_parameter(&mut runtime, "weight", json!(1));
    tick(&mut runtime, 0.02);
    (before, vertex(&runtime))
}
#[test]
fn a_bone_set_operation_reaches_the_skinned_mesh_in_the_same_tick() {
    let params = json!({"joint":0,"operation":"set","translation":"value","weight":"weight"});
    assert_eq!(override_skin(params), (10., 3.));
}
#[test]
fn a_bone_offset_operation_reaches_the_skinned_mesh_in_the_same_tick() {
    let params = json!({"joint":0,"operation":"offset","translation":"value","weight":"weight"});
    assert_eq!(override_skin(params), (10., 13.));
}
#[test]
fn a_bone_copy_operation_reaches_the_skinned_mesh_in_the_same_tick() {
    let params = json!({"joint":0,"operation":"copy","source":1,"weight":"weight"});
    assert_eq!(override_skin(params), (10., 0.));
}
#[test]
fn a_graph_asset_stacks_constraints_with_runtime_weights_over_an_animation() {
    let dir = fixture();
    write(
        dir.path().join("graph.json"),
        json!({"version":1,"kind":"animation","nodes":[
        {"id":"b","node_type":"clip","params":{"clip":"b"}},
        {"id":"pull","node_type":"position_constraint","params":{"joint":0,"sources":[{"position":"at"}],"weight":"pull"}},
        {"id":"push","node_type":"bone_override","params":{"joint":0,"operation":"offset","translation":"by","weight":"push"}},
        {"id":"out","node_type":"output"}],
        "edges":[edge("b","pull","input"),edge("pull","push","input"),edge("push","out","pose")],
        "variables":[{"name":"at","type":"vec3","default":[2,0,0]},{"name":"by","type":"vec3","default":[1,0,0]},
            {"name":"pull","type":"float","default":0},{"name":"push","type":"float","default":0}]}),
    );
    patch(&dir, "scene.json", |scene| {
        scene["entities"][3]["components"]["custom"]["engine.AnimationGraphPlayer"]["data"]["parameters"] =
            json!({});
    });
    let mut runtime = runtime(&dir);
    assert_eq!(vertex(&runtime), 10.);
    for (pull, push, expected) in [(1., 0., 2.), (1., 1., 3.), (0.5, 0., 6.), (0., 0., 10.)] {
        set_graph_parameter(&mut runtime, "pull", json!(pull));
        set_graph_parameter(&mut runtime, "push", json!(push));
        tick(&mut runtime, 0.02);
        assert!((vertex(&runtime) - expected).abs() < 1e-4, "{pull} {push}");
    }
}
