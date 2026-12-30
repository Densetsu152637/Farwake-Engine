use bevy_ecs::prelude::*;
use engine_project::Result;
use engine_project::ai::env_query::{
    Poll, QueryHandle, cancel_query, run_query, submit_query, take_query,
};
use engine_project::simulation::{BakeInput, BakeSettings, NavMeshDocument, Obstacle};
use engine_project::*;
use serde_json::{Value, json};
use std::fs;

fn entity(id: &str, position: [f32; 3], custom: Value) -> Value {
    json!({"id":id,"name":id,"components":{"Transform":{"position":position},"custom":custom}})
}

fn component(name: &str, data: Value) -> Value {
    json!({ name: {"version":1,"data":data}})
}

fn merged(parts: Vec<Value>) -> Value {
    let mut out = serde_json::Map::new();
    for part in parts {
        out.extend(part.as_object().unwrap().clone());
    }
    Value::Object(out)
}

fn queries(list: Value) -> Value {
    entity(
        "ai",
        [0.0; 3],
        component("engine.EnvironmentQueries", json!({"queries": list})),
    )
}

/// A guard at (1, 0, 1) with a navigation agent (no navmesh of its own).
fn guard(extra: Vec<Value>) -> Value {
    let mut parts = vec![component("engine.NavigationAgent", json!({"speed":4}))];
    parts.extend(extra);
    entity("guard", [1.0, 0.0, 1.0], merged(parts))
}

fn physics() -> Value {
    entity(
        "physics",
        [0.0; 3],
        component(
            "engine.PhysicsSettings",
            json!({"gravity_3d":[0.,0.,0.],"layers":["world"]}),
        ),
    )
}

fn wall() -> Value {
    entity(
        "wall",
        [5.0, 0.5, 2.0],
        component(
            "engine.PhysicsBody3D",
            json!({"motion":"fixed","half_extents":[0.25,1.5,3.0],"material":{"layer_name":"world"}}),
        ),
    )
}

fn floor(obstacles: Vec<Obstacle>, settings: BakeSettings) -> NavMeshDocument {
    NavMeshDocument {
        version: 1,
        input: BakeInput {
            vertices: vec![[0., 0., 0.], [10., 0., 0.], [10., 0., 10.], [0., 0., 10.]],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
            obstacles,
            settings,
        },
    }
}

fn project(graphs: &[(&str, Value)], entities: Vec<Value>) -> tempfile::TempDir {
    let obstacle = Obstacle {
        min: [4., -1., 3.],
        max: [6., 3., 7.],
    };
    let document = floor(vec![obstacle], BakeSettings::default());
    project_on_floor(graphs, entities, &document, &[("nav", "navigation.json")])
}

fn project_on_floor(
    graphs: &[(&str, Value)],
    entities: Vec<Value>,
    document: &NavMeshDocument,
    meshes: &[(&str, &str)],
) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let mut assets = Vec::new();
    for (id, file) in meshes {
        fs::write(dir.path().join(file), serde_json::to_vec(document).unwrap()).unwrap();
        assets.push(json!({"id":id,"kind":"navigation","path":file}));
    }
    for (id, graph) in graphs {
        let file = format!("{id}.graph.json");
        fs::write(
            dir.path().join(&file),
            serde_json::to_vec_pretty(graph).unwrap(),
        )
        .unwrap();
        assets.push(json!({"id":id,"kind":"graph","path":file}));
    }
    fs::write(
        dir.path().join("project.json"),
        json!({"schema":1,"name":"queries","startup_scene":"scene.json","assets":assets})
            .to_string(),
    )
    .unwrap();
    fs::write(
        dir.path().join("scene.json"),
        json!({"schema":1,"scene_id":"main","entities":entities}).to_string(),
    )
    .unwrap();
    dir
}

#[derive(Resource, Default)]
struct Log(Vec<(String, Value)>);
fn record(world: &mut World, _: Entity, event: &EngineEvent) -> Result<()> {
    world
        .resource_mut::<Log>()
        .0
        .push((event.name.clone(), event.payload.clone()));
    Ok(())
}

fn started(dir: &tempfile::TempDir) -> Runtime {
    let mut runtime =
        Runtime::new(Project::load(dir.path().join("project.json")).unwrap()).unwrap();
    runtime
        .app_mut()
        .world_mut()
        .insert_resource(Log::default());
    register_event_handler(runtime.app_mut(), "record", record).unwrap();
    runtime.start().unwrap();
    runtime
}

fn tick(runtime: &mut Runtime, n: usize) {
    for _ in 0..n {
        runtime.tick(0.1, InputSnapshot::default()).unwrap();
    }
}

fn status(runtime: &Runtime) -> Value {
    serde_json::to_value(runtime.try_snapshot().unwrap().env_queries).unwrap()
}

fn near(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-3)
}

fn error_code(error: Error) -> String {
    error.diagnostics[0].code.clone()
}

#[test]
fn queries_project_onto_the_navmesh_and_test_physics_line_of_sight() {
    let list = json!([
        {"name":"ring","navmesh":"nav","project_to_navmesh":true,"snap_distance":0.2,
         "generator":{"type":"circle","center":[5,0,5],"radius":1.5,"count":8},
         "select":{"top_n":16}},
        {"name":"west","generator":{"type":"circle","center":[3,0,2],"radius":0.5,"count":4},
         "tests":[{"type":"line_of_sight","from_height":0.5,"to_height":0.5}],
         "select":{"top_n":16}},
        {"name":"east","generator":{"type":"circle","center":[8,0,2],"radius":0.5,"count":4},
         "tests":[{"type":"line_of_sight","from_height":0.5,"to_height":0.5}],
         "select":{"top_n":16}},
        {"name":"hidden","generator":{"type":"circle","center":[8,0,2],"radius":0.5,"count":4},
         "tests":[{"type":"line_of_sight","from_height":0.5,"to_height":0.5,"invert":true}],
         "select":{"top_n":16}},
        {"name":"near","navmesh":"nav",
         "generator":{"type":"circle","radius":4,"count":8,"rings":2},
         "tests":[{"type":"reachable"},
                  {"type":"path_length","max":8,"score":"lower_better"}],
         "select":{"top_n":3}}
    ]);
    let dir = project(&[], vec![physics(), wall(), queries(list), guard(vec![])]);
    let mut runtime = started(&dir);
    tick(&mut runtime, 1);
    let guard = runtime.entity("guard").unwrap();
    let w = runtime.app_mut().world_mut();

    // Points inside the obstacle footprint cannot be snapped and are dropped.
    let ring = run_query(w, guard, "ring", None).unwrap();
    assert_eq!(ring.generated, 8);
    assert!(
        ring.rejected >= 2,
        "the points inside the obstacle are dropped: {}",
        ring.rejected
    );
    assert_eq!(ring.items.len() + ring.rejected, 8);
    assert!(ring.items.iter().all(|s| s.item.position[1].abs() < 0.05));

    // The wall at x = 5 blocks the guard's view of the east side only.
    assert_eq!(run_query(w, guard, "west", None).unwrap().items.len(), 4);
    assert_eq!(run_query(w, guard, "east", None).unwrap().items.len(), 0);
    assert_eq!(run_query(w, guard, "hidden", None).unwrap().items.len(), 4);

    // Reachable points ranked by path length, shortest first.
    let near_points = run_query(w, guard, "near", None).unwrap();
    assert_eq!(near_points.items.len(), 3);
    let scores: Vec<f32> = near_points.items.iter().map(|s| s.score).collect();
    assert!(scores.windows(2).all(|p| p[0] >= p[1]), "{scores:?}");

    // The telemetry lists the most recent queries, newest last.
    tick(&mut runtime, 1);
    let status = status(&runtime);
    assert_eq!(status["templates"], 5);
    assert_eq!(status["completed"], 5);
    let recent = status["recent"].as_array().unwrap();
    assert_eq!(recent.last().unwrap()["query"], "near");
    assert_eq!(recent.last().unwrap()["querier"], "guard");
}

#[test]
fn a_query_that_cannot_run_fails_with_a_reason() {
    let list = json!([
        {"name":"needs_mesh","project_to_navmesh":true,
         "generator":{"type":"circle","radius":2,"count":4}},
        {"name":"needs_target","generator":{"type":"circle","center":"target","radius":2,"count":4}},
        {"name":"needs_key","generator":{"type":"circle","center":{"key":"nope"},"radius":2,"count":4}}
    ]);
    let dir = project(&[], vec![queries(list), guard(vec![])]);
    let mut runtime = started(&dir);
    let guard = runtime.entity("guard").unwrap();
    let w = runtime.app_mut().world_mut();
    assert_eq!(
        error_code(run_query(w, guard, "missing", None).unwrap_err()),
        "env_query.unknown"
    );
    assert_eq!(
        error_code(run_query(w, guard, "needs_mesh", None).unwrap_err()),
        "env_query.navmesh.missing"
    );
    let no_target = run_query(w, guard, "needs_target", None).unwrap_err();
    assert_eq!(error_code(no_target), "env_query.start");
    assert!(run_query(w, guard, "needs_target", Some([0.0; 3])).is_ok());
    assert_eq!(
        error_code(run_query(w, guard, "needs_key", None).unwrap_err()),
        "env_query.start"
    );
}

const GOAL: [f32; 3] = [5., 0., 5.];

fn snap_queries() -> Value {
    let point = json!({"type":"grid","center":"target","half_extent":0,"spacing":1});
    queries(json!([
        {"name":"reach","generator":point,"tests":[{"type":"reachable"}]},
        {"name":"inverted","generator":point,"tests":[{"type":"reachable","invert":true}]},
        {"name":"projection_only","generator":point,"project_to_navmesh":true,"snap_distance":1.5},
        {"name":"length","navmesh":"nav","generator":point,"tests":[{"type":"path_length","min":0}]},
        {"name":"other","navmesh":"other","generator":point,"tests":[{"type":"reachable"}]},
        {"name":"project","generator":point,"project_to_navmesh":true,"snap_distance":1.5,
         "tests":[{"type":"reachable"}]},
        {"name":"sliced","generator":{"type":"circle","center":[5,1,5],"radius":0.2,"count":64},
         "tests":[{"type":"reachable"}]}
    ]))
}

fn snap_project() -> (tempfile::TempDir, Runtime, Entity) {
    snap_walker(
        &[("walk", super::navigation_service::move_tree(json!(GOAL)))],
        merged(vec![
            component(
                "engine.NavigationAgent",
                json!({"speed":2,"query":{"max_distance":0.1}}),
            ),
            component(
                "engine.BehaviorTreeAgent",
                json!({"graph":"walk","navmesh":"nav"}),
            ),
        ]),
    )
}

fn snap_walker(
    graphs: &[(&str, Value)],
    components: Value,
) -> (tempfile::TempDir, Runtime, Entity) {
    let mut walker = entity("walker", [1., 0., 5.], components);
    walker["components"]["EventBindings"] = json!({"bindings":[
        {"event":"navigation.repathed","handler":"record"},
        {"event":"navigation.failed","handler":"record"}
    ]});
    let block = entity(
        "block",
        [5., 0., 8.],
        component(
            "engine.NavigationObstacle",
            json!({"navmesh":"nav","half_extents":[1,1,1]}),
        ),
    );
    let settings = BakeSettings {
        cell_size: 0.5,
        agent_radius: 0.,
        ..Default::default()
    };
    let dir = project_on_floor(
        graphs,
        vec![walker, block, snap_queries()],
        &floor(vec![], settings),
        &[("nav", "navigation.json"), ("other", "other.json")],
    );
    let runtime = started(&dir);
    let walker = runtime.entity("walker").unwrap();
    (dir, runtime, walker)
}

#[test]
fn path_tests_agree_with_move_to_when_a_carve_moves_over_the_goal() {
    let (_dir, mut runtime, walker) = snap_project();
    let block = runtime.entity("block").unwrap();
    let path_results = |world: &mut World| {
        ["reach", "length"].map(|name| {
            let result = run_query(world, walker, name, Some(GOAL)).unwrap();
            assert_eq!(result.generated, 1);
            result.items.len()
        })
    };
    tick(&mut runtime, 3);
    let world = runtime.app_mut().world_mut();
    let log = &world.resource::<Log>().0;
    assert!(
        log.iter().any(|(name, payload)| {
            name == "navigation.repathed" && payload["target"] == json!(GOAL)
        }),
        "{log:?}"
    );
    assert_eq!(path_results(world), [1, 1]);

    // The closest open floor is now 1 m away. The walker can only snap 0.1 m.
    world.get_mut::<Transform>(block).unwrap().position = GOAL;
    tick(&mut runtime, 2);
    let world = runtime.app_mut().world_mut();
    let log = &world.resource::<Log>().0;
    assert!(
        log.iter().any(|(name, payload)| {
            name == "navigation.failed"
                && payload["target"] == json!(GOAL)
                && payload["reason"] == "blocked"
        }),
        "{log:?}"
    );
    assert_eq!(path_results(world), [0, 0]);
}

#[test]
fn a_disabled_behavior_tree_does_not_mask_the_state_tree_move_limit() {
    let state = json!({"version":1,"kind":"state_tree","variables":[],
        "nodes":[{"id":"root","node_type":"root"},{"id":"walk","node_type":"state","params":{}},
                 {"id":"move","node_type":"move_to","params":{"target":GOAL}}],
        "edges":[{"from":{"node":"root","port":"children"},"to":{"node":"walk","port":"parent"}},
                 {"from":{"node":"walk","port":"tasks"},"to":{"node":"move","port":"owner"}}]});
    let graphs = [
        ("st", state),
        ("bt", super::navigation_service::move_tree(json!(GOAL))),
    ];
    for (query, expected, event) in [
        (json!({}), 1, "navigation.repathed"),
        (json!({"max_distance":0.1}), 0, "navigation.failed"),
    ] {
        let components = merged(vec![
            component("engine.NavigationAgent", json!({"speed":2,"query":query})),
            component(
                "engine.BehaviorTreeAgent",
                json!({"graph":"bt","enabled":false,"navmesh":"other"}),
            ),
            component(
                "engine.StateTreeAgent",
                json!({"graph":"st","navmesh":"nav"}),
            ),
        ]);
        let (_dir, mut runtime, walker) = snap_walker(&graphs, components);
        let block = runtime.entity("block").unwrap();
        let world = runtime.app_mut().world_mut();
        let agent = world.get::<simulation::NavigationAgent>(walker).unwrap();
        assert!(agent.navmesh.is_none() && agent.target.is_none());
        world.get_mut::<Transform>(block).unwrap().position = GOAL;
        let counts = ["length", "reach"].map(|name| {
            run_query(world, walker, name, Some(GOAL))
                .unwrap()
                .items
                .len()
        });
        let other = run_query(world, walker, "other", Some([5., 1., 5.])).unwrap();

        tick(&mut runtime, 2);
        let log = &runtime.app().world().resource::<Log>().0;
        assert!(
            log.iter()
                .any(|(name, data)| name == event && data["target"] == json!(GOAL)),
            "{log:?}"
        );
        assert_eq!(counts, [expected, expected], "{query}");
        assert_eq!(other.items.len(), 1, "the unrelated mesh keeps its default");
    }
}

#[test]
fn an_explicit_query_can_use_either_enabled_tree_before_movement() {
    let idle = json!({"version":1,"kind":"behavior_tree",
        "nodes":[{"id":"root","node_type":"root"},{"id":"wait","node_type":"wait","params":{"seconds":100.0}}],
        "edges":[{"from":{"node":"root","port":"child"},"to":{"node":"wait","port":"parent"}}]});
    let mut seek = seek_graph();
    seek["variables"][0]["default"] = json!(GOAL);
    seek["nodes"][2]["params"]["params"]["query"] = json!("length");
    let components = merged(vec![
        component(
            "engine.NavigationAgent",
            json!({"query":{"max_distance":0.1}}),
        ),
        component(
            "engine.BehaviorTreeAgent",
            json!({"graph":"idle","navmesh":"other"}),
        ),
        component(
            "engine.StateTreeAgent",
            json!({"graph":"seek","navmesh":"nav"}),
        ),
    ]);
    let (_dir, mut runtime, walker) = snap_walker(&[("idle", idle), ("seek", seek)], components);
    let block = runtime.entity("block").unwrap();
    let world = runtime.app_mut().world_mut();
    world.get_mut::<Transform>(block).unwrap().position = GOAL;
    // Only nav has the carve. With no explicit mesh the behavior tree wins.
    let implicit = run_query(world, walker, "reach", Some(GOAL)).unwrap();
    assert_eq!(implicit.items.len(), 1);
    let raised = run_query(world, walker, "other", Some([5., 1., 5.])).unwrap();
    assert!(raised.items.is_empty());

    // The state tree explicitly asks for a path on nav, and must reject the carve.
    tick(&mut runtime, 3);
    let trees = serde_json::to_value(runtime.try_snapshot().unwrap().state_trees).unwrap();
    assert_eq!(trees["agents"][0]["active_path"], json!(["stuck"]));
    let status = engine_project::ai::env_query::status(runtime.app().world()).unwrap();
    let path = status
        .recent
        .iter()
        .find(|entry| entry.querier == "walker" && entry.query == "length")
        .expect("the walker's length query must have completed");
    assert_eq!((path.generated, path.rejected, path.items), (1, 1, 0));

    // Once the agent has a movement mesh, it takes precedence over either tree.
    let world = runtime.app_mut().world_mut();
    let mut agent = world
        .get_mut::<simulation::NavigationAgent>(walker)
        .unwrap();
    agent.navmesh = Some("other".to_owned());
    agent.target = Some(GOAL);
    let unrelated = run_query(world, walker, "length", Some(GOAL)).unwrap();
    assert_eq!(unrelated.items.len(), 1);
}

#[test]
fn path_snap_is_local_to_the_movement_mesh_and_independent_of_projection() {
    let (_dir, mut runtime, walker) = snap_project();
    let observer = runtime.entity("ai").unwrap();
    let world = runtime.app_mut().world_mut();
    // Before move_to starts, the tree supplies the walker's mesh.
    let raised = Some([5., 1., 5.]);
    let mut query = |who, name| run_query(world, who, name, raised).unwrap();
    assert_eq!(query(observer, "length").items.len(), 1);
    assert_eq!(query(walker, "other").items.len(), 1);
    assert!(near(query(walker, "project").items[0].item.position, GOAL));
    assert!(query(walker, "reach").items.is_empty());
    assert!(query(walker, "length").items.is_empty());

    // EQS keeps its own search budget and honours the agent's area filter.
    let mut agent = world
        .get_mut::<simulation::NavigationAgent>(walker)
        .unwrap();
    agent.query.max_distance = 1.5;
    agent.query.max_expansions = 0;
    let reach = |world: &mut World| run_query(world, walker, "reach", raised).unwrap();
    assert_eq!(reach(world).items.len(), 1);
    world
        .get_mut::<simulation::NavigationAgent>(walker)
        .unwrap()
        .filter
        .exclude
        .push(0);
    assert!(reach(world).items.is_empty());
}

#[test]
fn invalid_path_snap_cannot_pass_an_inverted_reachability_test() {
    let (_dir, mut runtime, walker) = snap_project();
    let world = runtime.app_mut().world_mut();
    let set_snap = |world: &mut World, distance| {
        world
            .get_mut::<simulation::NavigationAgent>(walker)
            .unwrap()
            .query
            .max_distance = distance;
    };
    for distance in [-1., f32::NAN, 1001.] {
        set_snap(world, distance);
        let error = run_query(world, walker, "inverted", Some(GOAL)).unwrap_err();
        assert_eq!(error_code(error), "env_query.start");
        for name in ["reach", "length", "project"] {
            let error = submit_query(world, walker, name, Some(GOAL)).unwrap_err();
            assert_eq!(error_code(error), "env_query.start", "{name}: {distance}");
        }
    }
    let status = engine_project::ai::env_query::status(world).unwrap();
    assert_eq!(
        (status.running, status.finished_untaken, status.completed),
        (0, 0, 0)
    );

    // Neither of these queries uses the invalid movement snap distance.
    let raised = Some([5., 1., 5.]);
    let projected = run_query(world, walker, "projection_only", raised).unwrap();
    assert!(near(projected.items[0].item.position, GOAL));
    let other = run_query(world, walker, "other", raised).unwrap();
    assert_eq!(other.items.len(), 1);

    set_snap(world, 0.1);
    let reachable = run_query(world, walker, "reach", Some(GOAL)).unwrap();
    let inverted = run_query(world, walker, "inverted", Some(GOAL)).unwrap();
    assert_eq!(reachable.items.len(), 1);
    assert!(inverted.items.is_empty());
}

#[test]
fn a_sliced_path_query_keeps_the_snap_limit_at_submission() {
    let (_dir, mut runtime, walker) = snap_project();
    let world = runtime.app_mut().world_mut();
    let handle = submit_query(world, walker, "sliced", None).unwrap();
    assert_eq!(take_query(world, handle), Poll::Pending);
    world
        .get_mut::<simulation::NavigationAgent>(walker)
        .unwrap()
        .query
        .max_distance = 1.5;
    engine_project::ai::env_query::step(world).unwrap();
    let Poll::Ready(result) = take_query(world, handle) else {
        panic!("query did not finish")
    };
    assert_eq!((result.generated, result.rejected), (64, 64));
    let fresh = run_query(world, walker, "sliced", None).unwrap();
    assert_eq!((fresh.generated, fresh.rejected), (64, 0));
}

fn sliced_path_query() -> (tempfile::TempDir, Runtime, Entity) {
    let list = json!([{"name":"paths","navmesh":"nav",
        "generator":{"type":"circle","center":[2,0,2],"radius":0.2,"count":64},
        "tests":[{"type":"reachable"}],"select":{"top_n":16}}]);
    let dir = project(&[], vec![queries(list), guard(vec![])]);
    let runtime = started(&dir);
    let guard = runtime.entity("guard").unwrap();
    (dir, runtime, guard)
}

#[test]
fn a_sliced_path_query_uses_one_filter_and_releases_the_finished_overlay() {
    use engine_project::simulation::{NavigationAgent, navigation_map};
    use std::sync::Arc;
    let (_dir, mut runtime, guard) = sliced_path_query();
    let world = runtime.app_mut().world_mut();
    let expected = run_query(world, guard, "paths", None).unwrap();
    assert_eq!((expected.generated, expected.rejected), (64, 0));
    let map = navigation_map(world, "nav").unwrap();
    let baseline = Arc::strong_count(&map.overlay);
    let handle = submit_query(world, guard, "paths", None).unwrap();
    assert_eq!(take_query(world, handle), Poll::Pending);
    assert_eq!(Arc::strong_count(&map.overlay), baseline + 1);
    world
        .get_mut::<NavigationAgent>(guard)
        .unwrap()
        .filter
        .exclude
        .push(0);
    engine_project::ai::env_query::step(world).unwrap();
    assert_eq!(Arc::strong_count(&map.overlay), baseline);
    let Poll::Ready(result) = take_query(world, handle) else {
        panic!("query did not finish")
    };
    assert_eq!(result.rejected, expected.rejected);
    assert_eq!(result.items, expected.items);
    let fresh = run_query(world, guard, "paths", None).unwrap();
    assert_eq!((fresh.generated, fresh.rejected), (64, 64));
}

#[test]
fn a_despawned_querier_releases_its_overlay_before_polling() {
    use std::sync::Arc;
    let (_dir, mut runtime, guard) = sliced_path_query();
    let world = runtime.app_mut().world_mut();
    let map = simulation::navigation_map(world, "nav").unwrap();
    let baseline = Arc::strong_count(&map.overlay);
    let handle = submit_query(world, guard, "paths", None).unwrap();
    assert_eq!(take_query(world, handle), Poll::Pending);
    assert!(world.despawn(guard));
    engine_project::ai::env_query::step(world).unwrap();
    assert_eq!(Arc::strong_count(&map.overlay), baseline);
    assert!(matches!(take_query(world, handle), Poll::Failed(_)));
}

#[test]
fn a_big_query_spreads_over_ticks_and_can_be_cancelled() {
    let list = json!([
        {"name":"big","navmesh":"nav","project_to_navmesh":true,
         "generator":{"type":"grid","center":[5,0,5],"half_extent":10,"spacing":1},
         "tests":[{"type":"distance","to":[5,0,5],"score":"lower_better"}],
         "select":{"top_n":2}}
    ]);
    let dir = project(&[], vec![queries(list), guard(vec![])]);
    let mut runtime = started(&dir);
    let guard = runtime.entity("guard").unwrap();
    let handle = submit_query(runtime.app_mut().world_mut(), guard, "big", None).unwrap();
    // 441 projections cost far more than the 256 units a new query spends at once.
    assert_eq!(
        take_query(runtime.app_mut().world_mut(), handle),
        Poll::Pending
    );
    assert_eq!(status(&runtime)["running"], 1);
    let mut result = None;
    for _ in 0..5 {
        tick(&mut runtime, 1);
        if let Poll::Ready(r) = take_query(runtime.app_mut().world_mut(), handle) {
            result = Some(r);
            break;
        }
    }
    let result = result.expect("finishes within a few ticks");
    assert!(result.steps >= 2, "{} steps", result.steps);
    assert_eq!(result.generated, 441);
    assert_eq!(result.items.len(), 2);
    assert_eq!(
        take_query(runtime.app_mut().world_mut(), handle),
        Poll::Unknown,
        "a result is taken once"
    );
    // Same result as the synchronous run.
    let again = run_query(runtime.app_mut().world_mut(), guard, "big", None).unwrap();
    assert_eq!(again.items, result.items);
    // Cancelling drops a running query.
    let h2 = submit_query(runtime.app_mut().world_mut(), guard, "big", None).unwrap();
    cancel_query(runtime.app_mut().world_mut(), h2);
    assert_eq!(take_query(runtime.app_mut().world_mut(), h2), Poll::Unknown);
    assert_eq!(
        take_query(runtime.app_mut().world_mut(), QueryHandle(9999)),
        Poll::Unknown
    );
}

fn seek_graph() -> Value {
    let node = |id: &str, ty: &str, params: Value| json!({"id":id,"node_type":ty,"params":params});
    let edge = |from: &str, port: &str, to: &str, to_port: &str| json!({"from":{"node":from,"port":port},"to":{"node":to,"port":to_port}});
    json!({"version":1,"kind":"state_tree",
        "variables":[
            {"name":"threat","type":"vec3","default":[8.0,0.0,8.0]},
            {"name":"cover","type":"vec3"},
            {"name":"who","type":"entity"}],
        "nodes":[
            {"id":"root","node_type":"root"},
            node("look","state",json!({})),
            node("pick","native_task",json!({"name":"engine.run_query",
                "params":{"query":"cover_pick","target_key":"threat","position_key":"cover"}})),
            node("found","transition",json!({"trigger":"on_succeeded","target":"state","state":"hide"})),
            node("lost","transition",json!({"trigger":"on_failed","target":"state","state":"stuck"})),
            node("hide","state",json!({})),
            node("stuck","state",json!({}))],
        "edges":[
            edge("root","children","look","parent"),
            edge("look","tasks","pick","owner"),
            edge("look","transitions","found","owner"),
            edge("look","transitions","lost","owner"),
            edge("root","children","hide","parent"),
            edge("root","children","stuck","parent")]})
}

fn cover_templates() -> Value {
    json!([
        {"name":"cover_pick","navmesh":"nav","project_to_navmesh":true,"snap_distance":0.5,
         "generator":{"type":"circle","center":"target","radius":3,"rings":2,"count":8},
         "tests":[{"type":"reachable"},
                  {"type":"distance","to":"target","score":"higher_better","weight":2},
                  {"type":"path_length","score":"lower_better"}],
         "select":{"top_n":1}},
        {"name":"empty","generator":{"type":"circle","radius":2,"count":4},
         "tests":[{"type":"distance","max":0.5}]}
    ])
}

#[test]
fn the_run_query_task_feeds_a_state_tree_blackboard() {
    let dir = project(
        &[("seek", seek_graph())],
        vec![
            queries(cover_templates()),
            guard(vec![component(
                "engine.StateTreeAgent",
                json!({"graph":"seek"}),
            )]),
        ],
    );
    let mut runtime = started(&dir);
    tick(&mut runtime, 3);
    let trees = serde_json::to_value(runtime.try_snapshot().unwrap().state_trees).unwrap();
    assert_eq!(
        trees["agents"][0]["active_path"],
        json!(["hide"]),
        "{trees}"
    );
    let cover = &trees["agents"][0]["blackboard"]["cover"];
    // The same query run natively with the same target gives the same answer.
    let guard = runtime.entity("guard").unwrap();
    let native = run_query(
        runtime.app_mut().world_mut(),
        guard,
        "cover_pick",
        Some([8.0, 0.0, 8.0]),
    )
    .unwrap();
    let expected = native.items[0].item.position;
    let found: Vec<f64> = cover
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    assert!(
        near(
            [found[0] as f32, found[1] as f32, found[2] as f32],
            expected
        ),
        "{found:?} vs {expected:?}"
    );
}

#[test]
fn the_run_query_task_fails_when_nothing_qualifies_and_works_in_behavior_trees() {
    // No point lies within 0.5 of the querier on a radius-2 circle: the task fails and
    // the state tree takes the failure branch.
    let mut graph = seek_graph();
    graph["nodes"][2]["params"]["params"]["query"] = json!("empty");
    graph["nodes"][2]["params"]["params"]
        .as_object_mut()
        .unwrap()
        .remove("target_key");
    let dir = project(
        &[("seek", graph)],
        vec![
            queries(cover_templates()),
            guard(vec![component(
                "engine.StateTreeAgent",
                json!({"graph":"seek"}),
            )]),
        ],
    );
    let mut runtime = started(&dir);
    tick(&mut runtime, 3);
    let trees = serde_json::to_value(runtime.try_snapshot().unwrap().state_trees).unwrap();
    assert_eq!(trees["agents"][0]["active_path"], json!(["stuck"]));

    // A behavior tree runs the same task through the same reserved name.
    let behavior = json!({"version":1,"kind":"behavior_tree",
        "variables":[{"name":"cover","type":"vec3"}],
        "nodes":[
            {"id":"root","node_type":"root"},
            {"id":"seq","node_type":"sequence"},
            {"id":"pick","node_type":"native_task","params":{"name":"engine.run_query",
                "params":{"query":"cover_pick","position_key":"cover"}}},
            {"id":"say","node_type":"emit_event","params":{"event":"cover.found"}}],
        "edges":[
            {"from":{"node":"root","port":"child"},"to":{"node":"seq","port":"parent"}},
            {"from":{"node":"seq","port":"children"},"to":{"node":"pick","port":"parent"}},
            {"from":{"node":"seq","port":"children"},"to":{"node":"say","port":"parent"}}]});
    // This query needs a target; give the template a literal center instead.
    let templates = json!([{"name":"cover_pick","navmesh":"nav","project_to_navmesh":true,
        "generator":{"type":"circle","center":[8,0,8],"radius":2,"count":8},
        "tests":[{"type":"distance","to":[8,0,8],"score":"higher_better"}]}]);
    let mut e = guard(vec![component(
        "engine.BehaviorTreeAgent",
        json!({"graph":"seek_bt"}),
    )]);
    e["components"]["EventBindings"] =
        json!({"bindings":[{"event":"cover.found","handler":"record"}]});
    let dir = project(&[("seek_bt", behavior)], vec![queries(templates), e]);
    let mut runtime = started(&dir);
    tick(&mut runtime, 3);
    let log = &runtime.app().world().resource::<Log>().0;
    assert!(log.iter().any(|(n, _)| n == "cover.found"), "{log:?}");
    let bt = serde_json::to_value(runtime.try_snapshot().unwrap().behavior_trees).unwrap();
    assert!(bt["agents"][0]["blackboard"]["cover"].is_array(), "{bt}");
}

#[test]
fn remembered_and_fresh_targets_keep_absolute_positions_across_rebases() {
    use engine_project::world::coordinates::rebase_now;

    let sensor = component(
        "engine.PerceptionSensor",
        json!({"team":1,"sight":{"range":20,"lose_range":24,"max_age":2},"forward":[1,0,0]}),
    );
    let stimulus = component("engine.PerceptionStimulus", json!({"team":2}));
    let list = json!([{"name":"seen","generator":{"type":"actors","source":"perceived"},
        "select":{"top_n":2}}]);
    let dir = project(
        &[],
        vec![
            queries(list),
            guard(vec![sensor]),
            entity("remembered", [4., 0., 1.], stimulus.clone()),
            entity("fresh", [9., 0., 1.], stimulus),
        ],
    );
    let mut runtime = started(&dir);
    tick(&mut runtime, 2);
    let guard = runtime.entity("guard").unwrap();
    let remembered = runtime.entity("remembered").unwrap();
    let fresh = runtime.entity("fresh").unwrap();
    let check = |world: &mut World| {
        let result = run_query(world, guard, "seen", None).unwrap();
        assert_eq!(result.items.len(), 2);
        for (subject, x) in [(remembered, 4.), (fresh, 9.)] {
            let item = result
                .items
                .iter()
                .find(|s| s.item.subject == Some(subject.to_bits()))
                .unwrap();
            assert_eq!(item.item.position, [x, 0., 1.]);
        }
    };
    let world = runtime.app_mut().world_mut();
    check(world);
    world.get_mut::<Transform>(remembered).unwrap().position = [-6., 0., 1.];
    tick(&mut runtime, 1);
    for offset in [128., -64.] {
        let world = runtime.app_mut().world_mut();
        rebase_now(world, [offset, 0., 0.]).unwrap();
        check(world);
        tick(&mut runtime, 1);
        let world = runtime.app_mut().world_mut();
        let known = world
            .resource::<engine_project::ai::Perceptions>()
            .known(guard);
        assert!(
            known
                .iter()
                .any(|k| k.subject == remembered.to_bits() && !k.sensed)
        );
        assert!(
            known
                .iter()
                .any(|k| k.subject == fresh.to_bits() && k.sensed)
        );
        check(world);
    }
}

#[test]
fn perceived_actors_are_a_generator() {
    let sensor = component(
        "engine.PerceptionSensor",
        json!({"team":1,"sight":{"range":20,"lose_range":24},"forward":[1,0,0]}),
    );
    let stimulus = |team| component("engine.PerceptionStimulus", json!({"team":team}));
    let list = json!([{"name":"threats","generator":{"type":"actors","source":"perceived",
        "affiliations":["hostile"]},
        "tests":[{"type":"distance","score":"lower_better"}]},
        {"name":"all","generator":{"type":"actors","source":"stimuli"},"select":{"top_n":16}}]);
    let dir = project(
        &[],
        vec![
            queries(list),
            guard(vec![sensor]),
            entity("near", [4.0, 0.0, 1.0], stimulus(2)),
            entity("far", [9.0, 0.0, 1.0], stimulus(2)),
            entity("ally", [3.0, 0.0, 1.0], stimulus(1)),
            entity("behind", [-5.0, 0.0, 1.0], stimulus(2)),
        ],
    );
    let mut runtime = started(&dir);
    tick(&mut runtime, 2);
    let guard = runtime.entity("guard").unwrap();
    let near_entity = runtime.entity("near").unwrap();
    let w = runtime.app_mut().world_mut();
    let threats = run_query(w, guard, "threats", None).unwrap();
    assert_eq!(
        threats.generated, 2,
        "near and far are seen; ally is friendly, behind unseen"
    );
    assert_eq!(threats.items[0].item.subject, Some(near_entity.to_bits()));
    assert!(near(threats.items[0].item.position, [4.0, 0.0, 1.0]));
    // Stimuli lists everyone with a stimulus except the querier, ordered by entity.
    let all = run_query(w, guard, "all", None).unwrap();
    assert_eq!(all.generated, 4);
}

#[test]
fn templates_are_validated_when_the_project_loads() {
    let load = |entities: Vec<Value>| {
        let dir = project(&[], entities);
        Project::load(dir.path().join("project.json"))
            .map(|_| ())
            .unwrap_err()
    };
    let circle = json!({"type":"circle","radius":2});
    let one = |q: Value| queries(json!([q]));
    assert_eq!(
        load(vec![one(json!({"name":"bad name","generator":circle}))]).diagnostics[0].code,
        "env_query.value.invalid"
    );
    assert_eq!(
        load(vec![one(
            json!({"name":"q","generator":circle,"tests":[{"type":"distance"}]})
        )])
        .diagnostics[0]
            .code,
        "env_query.value.invalid"
    );
    assert_eq!(
        load(vec![
            one(json!({"name":"q","generator":circle})),
            entity(
                "other",
                [0.0; 3],
                component(
                    "engine.EnvironmentQueries",
                    json!({"queries":[{"name":"q","generator":circle}]})
                )
            )
        ])
        .diagnostics[0]
            .code,
        "env_query.duplicate",
        "names are unique across the scene"
    );
    assert_eq!(
        load(vec![one(
            json!({"name":"q","generator":circle,"navmesh":"ghost"})
        )])
        .diagnostics[0]
            .code,
        "project.asset.unknown"
    );
    // Unknown fields and generator types do not parse.
    assert!(
        !load(vec![one(json!({"name":"q","generator":circle,"bogus":1}))])
            .diagnostics
            .is_empty()
    );
    assert!(
        !load(vec![one(json!({"name":"q","generator":{"type":"blob"}}))])
            .diagnostics
            .is_empty()
    );
    let many: Vec<Value> = (0..33)
        .map(|i| json!({"name":format!("q{i}"),"generator":circle}))
        .collect();
    assert_eq!(
        load(vec![queries(Value::Array(many))]).diagnostics[0].code,
        "component.schema.invalid"
    );
}

fn trace() -> (Value, Vec<(String, Value)>) {
    let dir = project(
        &[("seek", seek_graph())],
        vec![
            queries(cover_templates()),
            guard(vec![component(
                "engine.StateTreeAgent",
                json!({"graph":"seek"}),
            )]),
        ],
    );
    let mut runtime = started(&dir);
    tick(&mut runtime, 4);
    let guard = runtime.entity("guard").unwrap();
    run_query(
        runtime.app_mut().world_mut(),
        guard,
        "cover_pick",
        Some([2.0, 0.0, 9.0]),
    )
    .unwrap();
    (
        status(&runtime),
        runtime.app().world().resource::<Log>().0.clone(),
    )
}

#[test]
fn two_runs_give_identical_results_and_telemetry() {
    let (first, log) = trace();
    let (second, log2) = trace();
    assert_eq!(first, second);
    assert_eq!(log, log2);
    assert_eq!(first["completed"], 2);
}

#[test]
fn the_component_is_listed_with_a_schema_and_defaults() {
    let dir = project(&[], vec![guard(vec![])]);
    let loaded = Project::load(dir.path().join("project.json")).unwrap();
    let d = &loaded.component_catalog.0["engine.EnvironmentQueries"];
    assert_eq!(d.version, 1);
    assert_eq!(d.defaults["queries"], json!([]));
    let plain = project(&[], vec![guard(vec![])]);
    let mut runtime = started(&plain);
    tick(&mut runtime, 1);
    let snapshot = serde_json::to_value(runtime.try_snapshot().unwrap()).unwrap();
    assert!(snapshot.get("env_queries").is_none());
    assert!(snapshot.get("smart_objects").is_none());
}

#[test]
fn projected_queries_keep_absolute_positions_and_local_sight_lines_across_rebases() {
    use engine_project::world::coordinates::rebase_now;
    let list = json!([
        {"name":"paths","navmesh":"nav","project_to_navmesh":true,"snap_distance":0.5,
            "generator":{"type":"circle","center":[2,0.2,2],"radius":0.2,"count":64},
            "tests":[{"type":"reachable"},{"type":"distance","score":"lower_better"}],
            "select":{"top_n":16}},
        {"name":"east","generator":{"type":"circle","center":[8,0,2],"radius":0.5,"count":4},
            "tests":[{"type":"line_of_sight","from_height":0.5,"to_height":0.5}],"select":{"top_n":16}}
    ]);
    let dir = project(&[], vec![physics(), wall(), queries(list), guard(vec![])]);
    let mut runtime = started(&dir);
    tick(&mut runtime, 1);
    let guard = runtime.entity("guard").unwrap();
    let world = runtime.app_mut().world_mut();
    let original = run_query(world, guard, "paths", None).unwrap();
    assert_eq!((original.generated, original.rejected), (64, 0));
    assert!(
        run_query(world, guard, "east", None)
            .unwrap()
            .items
            .is_empty()
    );
    rebase_now(world, [128., 0., 0.]).unwrap();
    let handle = submit_query(world, guard, "paths", None).unwrap();
    assert_eq!(take_query(world, handle), Poll::Pending);
    rebase_now(world, [-64., 0., 0.]).unwrap();
    engine_project::ai::env_query::step(world).unwrap();
    let Poll::Ready(result) = take_query(world, handle) else {
        panic!("incomplete query")
    };
    assert_eq!(result.rejected, original.rejected);
    assert_eq!(result.items, original.items);
    assert!(
        run_query(world, guard, "east", None)
            .unwrap()
            .items
            .is_empty()
    );
}
