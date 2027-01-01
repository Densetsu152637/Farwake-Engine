//! move_to, smart objects and environment queries over the one navigation service.
use bevy_ecs::prelude::*;
use engine_project::Result;
use engine_project::ai::env_query::run_query;
use engine_project::simulation::*;
use engine_project::*;
use serde_json::{Value, json};
use std::fs;
use std::sync::Arc;

const OPEN: &[([f32; 2], [f32; 2])] = &[([0., 0.], [10., 10.])];
const ISLANDS: &[([f32; 2], [f32; 2])] = &[([0., 0.], [4., 10.]), ([6., 0.], [12., 10.])];
const EVENTS: [&str; 5] = [
    "navigation.repathed",
    "navigation.arrived",
    "navigation.failed",
    "navigation.link_entered",
    "navigation.link_exited",
];

fn entity(id: &str, position: [f32; 3], custom: Value) -> Value {
    let bindings: Vec<Value> = EVENTS
        .iter()
        .map(|e| json!({"event":e,"handler":"record"}))
        .collect();
    json!({"id":id,"name":id,"components":{"Transform":{"position":position},
        "EventBindings":{"bindings":bindings},"custom":custom}})
}
fn one(id: &str, position: [f32; 3], component: &str, data: Value) -> Value {
    entity(id, position, json!({component:{"version":1,"data":data}}))
}
fn agent(id: &str, from: [f32; 3], data: Value) -> Value {
    one(id, from, "engine.NavigationAgent", data)
}
fn go(to: [f32; 3], extra: Value) -> Value {
    let mut data = json!({"navmesh":"nav","target":to,"speed":2});
    data.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    data
}
fn scout() -> [Value; 2] {
    let goals = json!({"type":"circle","center":[9,0,5],"radius":0.1,"count":4});
    // The gap at x = 6 splits the direct route into legs of length 5 and 3.
    // Only one leg should need a detour at either obstacle position.
    let gap = [6., 0., 5.];
    let queries = json!([
        {"name":"short","navmesh":"nav","generator":goals,
         "tests":[{"type":"path_length","max":8.6,"score":"lower_better"}],
         "select":{"top_n":8}},
        {"name":"to_gap","navmesh":"nav",
         "generator":{"type":"circle","center":gap,"radius":0.1,"count":4},
         "tests":[{"type":"path_length","max":5.6}],
         "select":{"top_n":8}},
        {"name":"from_gap","navmesh":"nav","generator":goals,
         "tests":[{"type":"path_length","from":gap,"max":3.6}],
         "select":{"top_n":8}},
        {"name":"reach","navmesh":"nav","generator":goals,
         "tests":[{"type":"reachable"}],
         "select":{"top_n":8}}
    ]);
    [
        one(
            "queries",
            [0.; 3],
            "engine.EnvironmentQueries",
            json!({"queries":queries}),
        ),
        entity("scout", [1., 0., 5.], json!({})),
    ]
}

fn project(
    floors: &[([f32; 2], [f32; 2])],
    areas: (Vec<AreaDefinition>, Vec<AreaVolume>),
    graphs: &[(&str, Value)],
    entities: Vec<Value>,
) -> tempfile::TempDir {
    layered_project(
        floors.iter().map(|&(min, max)| (min, max, 0.)),
        areas,
        graphs,
        entities,
    )
}

fn layered_project(
    floors: impl IntoIterator<Item = ([f32; 2], [f32; 2], f32)>,
    areas: (Vec<AreaDefinition>, Vec<AreaVolume>),
    graphs: &[(&str, Value)],
    entities: Vec<Value>,
) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let (mut vertices, mut triangles) = (vec![], vec![]);
    for (min, max, y) in floors {
        let n = vertices.len() as u32;
        vertices.extend([
            [min[0], y, min[1]],
            [max[0], y, min[1]],
            [max[0], y, max[1]],
            [min[0], y, max[1]],
        ]);
        triangles.extend([[n, n + 1, n + 2], [n, n + 2, n + 3]]);
    }
    let document = NavMeshDocument {
        version: 1,
        input: BakeInput {
            vertices,
            triangles,
            obstacles: vec![],
            settings: BakeSettings {
                cell_size: 0.5,
                agent_radius: 0.,
                areas: areas.0,
                area_volumes: areas.1,
                ..Default::default()
            },
        },
    };
    fs::write(
        dir.path().join("navigation.json"),
        serde_json::to_vec(&document).unwrap(),
    )
    .unwrap();
    let mut assets = vec![json!({"id":"nav","kind":"navigation","path":"navigation.json"})];
    for (id, graph) in graphs {
        let file = format!("{id}.graph.json");
        fs::write(dir.path().join(&file), graph.to_string()).unwrap();
        assets.push(json!({"id":id,"kind":"graph","path":file}));
    }
    fs::write(
        dir.path().join("project.json"),
        json!({"schema":1,"name":"service","startup_scene":"scene.json","assets":assets})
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
fn plain(floors: &[([f32; 2], [f32; 2])], entities: Vec<Value>) -> tempfile::TempDir {
    project(floors, (vec![], vec![]), &[], entities)
}

#[derive(Resource, Default)]
struct Log(Vec<String>, Vec<(Entity, String)>);
fn record(world: &mut World, entity: Entity, event: &EngineEvent) -> Result<()> {
    let mut log = world.resource_mut::<Log>();
    log.0.push(event.name.clone());
    log.1.push((entity, event.name.clone()));
    Ok(())
}
fn start(dir: &tempfile::TempDir) -> Runtime {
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
fn tick(runtime: &mut Runtime) {
    runtime.tick(0.1, InputSnapshot::default()).unwrap();
}
fn pos(runtime: &Runtime, id: &str) -> [f32; 3] {
    world_transform(runtime.app().world(), runtime.entity(id).unwrap())
        .unwrap()
        .position()
}
fn count(runtime: &Runtime, name: &str) -> usize {
    let log = &runtime.app().world().resource::<Log>().0;
    log.iter().filter(|n| *n == name).count()
}
fn found(runtime: &mut Runtime, query: &str) -> usize {
    let scout = runtime.entity("scout").unwrap();
    run_query(runtime.app_mut().world_mut(), scout, query, None)
        .unwrap()
        .items
        .len()
}
fn change<C: Component<Mutability = bevy_ecs::component::Mutable>>(
    runtime: &mut Runtime,
    id: &str,
    edit: impl FnOnce(&mut C),
) {
    let entity = runtime.entity(id).unwrap();
    edit(&mut runtime.app_mut().world_mut().get_mut::<C>(entity).unwrap());
}
fn inside(p: [f32; 3], x: [f32; 2], z: [f32; 2]) -> bool {
    p[0] > x[0] && p[0] < x[1] && p[2] > z[0] && p[2] < z[1]
}
fn at(p: [f32; 3], q: [f32; 2]) -> bool {
    (p[0] - q[0]).hypot(p[2] - q[1]) < 0.2
}

pub(super) fn move_tree(target: Value) -> Value {
    // Stay at the destination after the first success. A completed root would
    // request another path on its next tick and hide a broken initial route.
    json!({"version":1,"kind":"behavior_tree","variables":[],
        "nodes":[{"id":"root","node_type":"root"},
                 {"id":"trip","node_type":"sequence","params":{}},
                 {"id":"move","node_type":"move_to","params":{"target":target}},
                 {"id":"hold","node_type":"wait","params":{"seconds":100.0}}],
        "edges":[{"from":{"node":"root","port":"child"},"to":{"node":"trip","port":"parent"}},
                 {"from":{"node":"trip","port":"children"},"to":{"node":"move","port":"parent"}},
                 {"from":{"node":"trip","port":"children"},"to":{"node":"hold","port":"parent"}}]})
}

// Only a behavior tree requests the move. The component starts without a route.
fn move_project(
    floors: &[([f32; 2], [f32; 2])],
    areas: (Vec<AreaDefinition>, Vec<AreaVolume>),
    mut entities: Vec<Value>,
) -> tempfile::TempDir {
    let mut graphs = Vec::new();
    for (i, entity) in entities.iter_mut().enumerate() {
        let custom = &mut entity["components"]["custom"];
        let Some(agent) = custom.get_mut("engine.NavigationAgent") else {
            continue;
        };
        let data = agent["data"].as_object_mut().unwrap();
        let target = data.remove("target").unwrap();
        let mesh = data.remove("navmesh").unwrap();
        let graph = format!("walk{i}");
        custom["engine.BehaviorTreeAgent"] =
            json!({"version":1,"data":{"graph":graph,"navmesh":mesh}});
        graphs.push((graph, move_tree(target)));
    }
    let assets: Vec<_> = graphs
        .iter()
        .map(|(id, graph)| (id.as_str(), graph.clone()))
        .collect();
    project(floors, areas, &assets, entities)
}

#[test]
fn move_to_and_path_queries_cross_an_authored_off_mesh_link() {
    let mut entities = vec![
        agent("a", [1., 0., 5.], go([9., 0., 5.], json!({}))),
        one(
            "link",
            [3.75, 0., 5.],
            "engine.OffMeshLink",
            json!({"navmesh":"nav","end":[6.25,0,5]}),
        ),
    ];
    entities.extend(scout());
    let dir = move_project(ISLANDS, (vec![], vec![]), entities);
    let mut runtime = start(&dir);
    tick(&mut runtime);
    assert_eq!(found(&mut runtime, "reach"), 4);
    for _ in 0..80 {
        tick(&mut runtime);
    }
    assert!(at(pos(&runtime, "a"), [9., 5.]), "{:?}", pos(&runtime, "a"));
    assert_eq!(count(&runtime, "navigation.link_entered"), 1);
    assert_eq!(count(&runtime, "navigation.arrived"), 1);
    assert_eq!(count(&runtime, "navigation.link_exited"), 1);
    change::<OffMeshLink>(&mut runtime, "link", |l| l.enabled = false);
    tick(&mut runtime);
    assert_eq!(found(&mut runtime, "reach"), 0);
}

#[test]
fn move_to_and_path_queries_honour_an_obstacle_placed_and_moved_during_play() {
    let mut entities = vec![
        agent("a", [1., 0., 5.], go([9., 0., 5.], json!({}))),
        one(
            "block",
            [5., 0., 5.],
            "engine.NavigationObstacle",
            json!({"navmesh":"nav","half_extents":[0.5,1,2],"enabled":false}),
        ),
    ];
    entities.extend(scout());
    let dir = move_project(OPEN, (vec![], vec![]), entities);
    let mut runtime = start(&dir);
    for _ in 0..5 {
        tick(&mut runtime);
    }
    let start = pos(&runtime, "a");
    assert!(start[0] > 1. && (start[2] - 5.).abs() < 0.1, "{start:?}");
    assert_eq!(found(&mut runtime, "short"), 4);
    change::<NavigationObstacle>(&mut runtime, "block", |o| o.enabled = true);
    for _ in 0..40 {
        tick(&mut runtime);
        let p = pos(&runtime, "a");
        assert!(!inside(p, [4.5, 5.5], [3., 7.]), "{p:?}");
        if p[0] >= 5. {
            break;
        }
    }
    let first = pos(&runtime, "a");
    assert!(first[0] >= 5. && (first[2] - 5.).abs() >= 2., "{first:?}");
    assert_eq!(found(&mut runtime, "short"), 0, "the query detours too");
    assert_eq!(found(&mut runtime, "reach"), 4);
    assert_eq!(found(&mut runtime, "to_gap"), 0);
    assert_eq!(found(&mut runtime, "from_gap"), 4);
    // Move it across the detour: only the strip below z = 2 stays open at x = 7.
    change::<Transform>(&mut runtime, "block", |t| t.position = [7., 0., 6.]);
    change::<NavigationObstacle>(&mut runtime, "block", |o| o.half_extents = [0.5, 1., 4.]);
    let mut crossed = None;
    for _ in 0..150 {
        let before = pos(&runtime, "a");
        tick(&mut runtime);
        let p = pos(&runtime, "a");
        assert!(!inside(p, [6.5, 7.5], [2.001, 10.]), "{p:?}");
        if before[0] < 7. && p[0] >= 7. {
            crossed = Some(p[2]);
        }
    }
    assert!(crossed.unwrap() <= 2.001, "{crossed:?}");
    assert_eq!(found(&mut runtime, "short"), 0);
    assert_eq!(found(&mut runtime, "reach"), 4);
    assert_eq!(found(&mut runtime, "to_gap"), 4);
    assert_eq!(found(&mut runtime, "from_gap"), 0);
    assert!(at(pos(&runtime, "a"), [9., 5.]));
    assert_eq!(count(&runtime, "navigation.arrived"), 1);
}

#[test]
fn a_cost_obstacle_reroutes_move_to_and_path_queries_without_a_rebuild() {
    let mut entities = vec![
        agent("a", [1., 0., 5.], go([9., 0., 5.], json!({}))),
        one(
            "mud",
            [5., 0., 5.],
            "engine.NavigationObstacle",
            json!({"navmesh":"nav","half_extents":[1,1,2],"cost":50,"enabled":false}),
        ),
    ];
    entities.extend(scout());
    let dir = move_project(OPEN, (vec![], vec![]), entities);
    let mut runtime = start(&dir);
    tick(&mut runtime);
    let before = navigation_map(runtime.app_mut().world_mut(), "nav").unwrap();
    assert_eq!(found(&mut runtime, "short"), 4);
    change::<NavigationObstacle>(&mut runtime, "mud", |o| o.enabled = true);
    for _ in 0..80 {
        tick(&mut runtime);
        let p = pos(&runtime, "a");
        assert!(!inside(p, [4., 6.], [3., 7.]), "{p:?}");
    }
    assert!(at(pos(&runtime, "a"), [9., 5.]));
    assert_eq!(count(&runtime, "navigation.arrived"), 1);
    assert_eq!(found(&mut runtime, "short"), 0);
    assert_eq!(found(&mut runtime, "reach"), 4, "the detours remain usable");
    let after = navigation_map(runtime.app_mut().world_mut(), "nav").unwrap();
    assert!(Arc::ptr_eq(&before.mesh, &after.mesh), "no rebake");
    assert_eq!(after.overlay.blocked_polygons(), 0, "nothing is carved");
}

#[test]
fn agents_with_different_area_filters_take_different_routes() {
    let areas = (
        vec![AreaDefinition {
            id: 1,
            cost: 1.,
            blocked: false,
        }],
        vec![AreaVolume {
            area: 1,
            min: [4., -1., 3.],
            max: [6., 1., 7.],
        }],
    );
    let entities = vec![
        agent("walks", [1., 0., 5.], go([9., 0., 5.], json!({}))),
        agent(
            "avoids",
            [1., 0., 5.],
            go([9., 0., 5.], json!({"filter":{"exclude":[1]}})),
        ),
        agent(
            "dislikes",
            [1., 0., 5.],
            go(
                [9., 0., 5.],
                json!({"filter":{"costs":[{"area":1,"cost":20}]}}),
            ),
        ),
    ];
    let dir = move_project(OPEN, areas, entities);
    let mut runtime = start(&dir);
    let mut entered = [false; 3];
    for _ in 0..80 {
        tick(&mut runtime);
        for (i, id) in ["walks", "avoids", "dislikes"].into_iter().enumerate() {
            entered[i] |= inside(pos(&runtime, id), [4.2, 5.8], [3.2, 6.8]);
        }
    }
    assert_eq!(entered, [true, false, false]);
    for id in ["walks", "avoids", "dislikes"] {
        assert!(at(pos(&runtime, id), [9., 5.]), "{id}");
    }
}

#[test]
fn a_failed_navigation_query_leaves_the_next_step_and_query_working() {
    let dir = plain(
        OPEN,
        vec![agent("a", [1., 0., 5.], go([9., 0., 5.], json!({})))],
    );
    let mut runtime = start(&dir);
    assert!(navigation_map(runtime.app_mut().world_mut(), "nav_typo").is_err());
    // `tick` unwraps, so a step that still loads the unknown mesh fails here.
    tick(&mut runtime);
    assert!(navigation_map(runtime.app_mut().world_mut(), "nav").is_ok());
}

#[test]
fn a_rejected_seventeenth_mesh_is_loaded_only_on_an_explicit_retry() {
    let agents = (0..16)
        .map(|i| {
            agent(
                &format!("walker{i}"),
                [1., 0., 5.],
                go([9., 0., 5.], json!({"navmesh":format!("floor{i}")})),
            )
        })
        .collect();
    let dir = plain(OPEN, agents);
    let path = dir.path().join("project.json");
    let mut manifest: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let assets = manifest["assets"].as_array_mut().unwrap();
    for i in 0..16 {
        let file = format!("floor{i}.json");
        fs::copy(dir.path().join("navigation.json"), dir.path().join(&file)).unwrap();
        assets.push(json!({"id":format!("floor{i}"),"kind":"navigation","path":file}));
    }
    fs::write(path, manifest.to_string()).unwrap();

    let mut runtime = start(&dir);
    let error = navigation_map(runtime.app_mut().world_mut(), "nav").unwrap_err();
    assert_eq!(error.diagnostics[0].code, "simulation.invalid");
    assert!(error.diagnostics[0].message.contains("mesh cache capacity"));
    // Free a slot before the next step. A retained query would silently fill it.
    let last = runtime.entity("walker15").unwrap();
    runtime
        .app_mut()
        .world_mut()
        .entity_mut(last)
        .remove::<NavigationAgent>();
    tick(&mut runtime);
    assert!(pos(&runtime, "walker0")[0] > 1.);
    let world = runtime.app_mut().world_mut();
    assert!(world.resource::<NavigationService>().map("nav").is_none());
    let snapshot = navigation_map(world, "nav").unwrap();
    // A valid query in the free slot must yield it when the sixteenth agent returns.
    world.entity_mut(last).insert(NavigationAgent {
        navmesh: Some("floor15".into()),
        target: Some([9., 0., 5.]),
        ..Default::default()
    });
    tick(&mut runtime);
    let service = runtime.app().world().resource::<NavigationService>();
    assert!(service.map("floor15").is_some());
    assert!(service.map("nav").is_none());
    assert!(snapshot.mesh.polygon_count() > 0);
}

const CROSSING_RADIUS: f32 = 0.4;

/// Smallest distance between the two agents crossing at (5, 5), and whether both arrived.
fn crossing(avoidance: bool) -> (f32, bool) {
    let extra = json!({"avoidance":avoidance,"radius":CROSSING_RADIUS});
    let dir = move_project(
        OPEN,
        (vec![], vec![]),
        vec![
            agent("a", [1., 0., 5.], go([9., 0., 5.], extra.clone())),
            agent("b", [5., 0., 1.], go([5., 0., 9.], extra)),
        ],
    );
    let mut runtime = start(&dir);
    let mut closest = f32::MAX;
    for _ in 0..200 {
        tick(&mut runtime);
        let (a, b) = (pos(&runtime, "a"), pos(&runtime, "b"));
        let separation = (a[0] - b[0]).hypot(a[2] - b[2]);
        assert!(separation.is_finite(), "{a:?} {b:?}");
        closest = closest.min(separation);
    }
    let arrived = at(pos(&runtime, "a"), [9., 5.]) && at(pos(&runtime, "b"), [5., 9.]);
    (closest, arrived)
}

#[test]
fn avoiding_move_to_agents_keep_their_separation_on_crossing_paths() {
    let sum_of_radii = CROSSING_RADIUS + CROSSING_RADIUS;
    let (closest, arrived) = crossing(true);
    assert!(
        closest >= sum_of_radii,
        "minimum separation {closest}, sum of radii {sum_of_radii}"
    );
    assert!(arrived);
    let (unassisted, arrived) = crossing(false);
    assert!(
        unassisted < sum_of_radii,
        "expected overlap without avoidance, minimum separation {unassisted}"
    );
    assert!(arrived);
}

#[test]
fn kinematic_limits_bound_speed_braking_and_the_stopping_point() {
    let limits = json!({"speed":4,"acceleration":2,"deceleration":4,"stopping_distance":1});
    let dir = plain(
        OPEN,
        vec![agent("a", [0.5, 0., 5.], go([9.5, 0., 5.], limits))],
    );
    let mut runtime = start(&dir);
    let (mut speed, mut top) = (0.0_f32, 0.0_f32);
    for _ in 0..100 {
        let before = pos(&runtime, "a")[0];
        tick(&mut runtime);
        let x = pos(&runtime, "a")[0];
        let next = (x - before) / 0.1;
        assert!(next <= 4. + 1e-3, "{next}");
        assert!(next - speed <= 0.2 + 1e-3, "{speed} -> {next}");
        assert!(speed - next <= 0.4 + 1e-3, "{speed} -> {next} at {x}");
        speed = next;
        top = top.max(next);
    }
    assert!(top > 3., "{top}");
    assert!((pos(&runtime, "a")[0] - 8.5).abs() < 0.01);
    assert_eq!(count(&runtime, "navigation.arrived"), 1);
}

#[test]
fn stopping_short_only_reports_link_ends_actually_crossed() {
    for (distance, entered) in [(6., 0), (4., 1)] {
        for avoidance in [false, true] {
            let dir = plain(
                ISLANDS,
                vec![
                    agent(
                        "walker",
                        [1., 0., 5.],
                        go([9., 0., 5.], json!({"avoidance":avoidance})),
                    ),
                    one(
                        "link",
                        [3.75, 0., 5.],
                        "engine.OffMeshLink",
                        json!({"navmesh":"nav","end":[6.25,0,5]}),
                    ),
                ],
            );
            let mut runtime = start(&dir);
            tick(&mut runtime);
            change::<NavigationAgent>(&mut runtime, "walker", |agent| {
                agent.stopping_distance = Some(distance)
            });
            for _ in 0..60 {
                tick(&mut runtime);
            }
            let p = pos(&runtime, "walker");
            assert!(at(p, [9. - distance, 5.]), "avoidance {avoidance}: {p:?}");
            assert_eq!(count(&runtime, "navigation.arrived"), 1);
            assert_eq!(count(&runtime, "navigation.link_entered"), entered);
            assert_eq!(count(&runtime, "navigation.link_exited"), 0);
        }
    }
}

const LOWER: [f32; 3] = [1., 0., 1.];
const UPPER: [f32; 3] = [1., 3., 1.];

fn stacked_floors(mut entities: Vec<Value>, graphs: &[(&str, Value)]) -> tempfile::TempDir {
    entities.push(one(
        "lift",
        LOWER,
        "engine.OffMeshLink",
        json!({"navmesh":"nav","end":UPPER}),
    ));
    layered_project(
        [0., 3.].map(|y| ([0., 0.], [4., 4.], y)),
        (vec![], vec![]),
        graphs,
        entities,
    )
}

fn check_climb(runtime: &mut Runtime, stop_y: f32) {
    for _ in 0..50 {
        let [x, y, z] = pos(runtime, "walker");
        tick(runtime);
        let p = pos(runtime, "walker");
        let step = (p[0] - x).hypot(p[1] - y).hypot(p[2] - z);
        assert!(step <= 0.10001, "step {step} m at {p:?} exceeded 1 m/s");
        if p[1] < stop_y - 1e-5 {
            assert_eq!(count(runtime, "navigation.link_exited"), 0);
            assert_eq!(count(runtime, "navigation.arrived"), 0);
        }
    }
    assert!((pos(runtime, "walker")[1] - stop_y).abs() < 1e-5);
    assert_eq!(count(runtime, "navigation.link_entered"), 1);
    let exits = usize::from(stop_y == UPPER[1]);
    assert_eq!(count(runtime, "navigation.link_exited"), exits);
    assert_eq!(count(runtime, "navigation.arrived"), 1);
}

#[test]
fn stacked_link_obeys_the_tick_budget_with_and_without_avoidance() {
    for avoidance in [false, true] {
        let path = go(UPPER, json!({"speed":1,"avoidance":avoidance}));
        let dir = stacked_floors(vec![agent("walker", LOWER, path)], &[]);
        check_climb(&mut start(&dir), 3.);
    }
}

#[test]
fn stacked_link_short_ticks_use_actual_elapsed_time_for_motion_and_acceleration() {
    let dt = 0.00005_f32;
    for avoidance in [false, true] {
        for acceleration in [None, Some(10.0_f32)] {
            let mut path = go(UPPER, json!({"speed":1,"avoidance":avoidance}));
            if let Some(a) = acceleration {
                path["acceleration"] = json!(a);
            }
            let dir = stacked_floors(vec![agent("walker", LOWER, path)], &[]);
            let mut runtime = start(&dir);
            for tick in [1., 2.] {
                let y = pos(&runtime, "walker")[1];
                runtime.tick(dt, InputSnapshot::default()).unwrap();
                let p = pos(&runtime, "walker");
                let travel = (p[0] - LOWER[0]).hypot(p[1] - y).hypot(p[2] - LOWER[2]);
                let speed = acceleration.map_or(1., |a| a * dt * tick);
                let expected = speed * dt;
                assert!(
                    (travel - expected).abs() <= expected * 1e-5,
                    "avoidance {avoidance}, acceleration {acceleration:?}, tick {tick}: {travel} m, expected {expected} m"
                );
            }
            assert_eq!(count(&runtime, "navigation.link_exited"), 0);
            assert_eq!(count(&runtime, "navigation.arrived"), 0);
        }
    }
}

fn stacked_crowd_project() -> tempfile::TempDir {
    let walker = one(
        "walker",
        LOWER,
        "engine.CrowdAgent",
        json!({"navmesh":"nav","target":UPPER,"max_speed":1}),
    );
    stacked_floors(vec![walker], &[])
}

#[test]
fn stacked_link_authored_crowd_uses_the_supplied_short_tick() {
    let dir = stacked_crowd_project();
    let mut runtime = start(&dir);
    let dt = 0.00005_f32;
    runtime.tick(dt, InputSnapshot::default()).unwrap();
    let p = pos(&runtime, "walker");
    assert!((p[1] - dt).abs() <= dt * 1e-5, "{p:?}");
    // The simulation queues link entry after this tick's event dispatch.
    assert_eq!(count(&runtime, "navigation.link_entered"), 0);
    runtime.tick(dt, InputSnapshot::default()).unwrap();
    assert_eq!(count(&runtime, "navigation.link_entered"), 1);
    assert_eq!(count(&runtime, "navigation.link_exited"), 0);
    assert_eq!(count(&runtime, "navigation.arrived"), 0);
}

#[test]
fn stacked_link_authored_crowd_does_not_move_on_a_zero_simulation_tick() {
    let dir = stacked_crowd_project();
    let mut runtime = start(&dir);
    engine_project::simulation::step(runtime.app_mut().world_mut(), 0.).unwrap();
    assert_eq!(pos(&runtime, "walker"), LOWER);
    tick(&mut runtime);
    let climbing = pos(&runtime, "walker");
    assert!((climbing[1] - 0.1).abs() < 1e-6);
    engine_project::simulation::step(runtime.app_mut().world_mut(), 0.).unwrap();
    assert_eq!(pos(&runtime, "walker"), climbing);
}

// The last 1/32 m fits inside the arrival radius, so the walker holds at the exit.
fn check_upper_floor_hold(path: Value) {
    let dir = stacked_floors(vec![agent("walker", LOWER, path)], &[]);
    let mut runtime = start(&dir);
    for _ in 0..40 {
        let y = pos(&runtime, "walker")[1];
        tick(&mut runtime);
        let p = pos(&runtime, "walker");
        assert_eq!([p[0], p[2]], [1., 1.]);
        assert!((0.0..=0.10001).contains(&(p[1] - y)), "{y} -> {p:?}");
        if count(&runtime, "navigation.arrived") > 0 {
            assert_eq!(p, UPPER, "at arrival");
            assert_eq!(count(&runtime, "navigation.link_exited"), 1);
            tick(&mut runtime);
            assert_eq!(pos(&runtime, "walker"), UPPER, "holding after arrival");
            break;
        }
    }
    assert_eq!(count(&runtime, "navigation.link_entered"), 1);
    assert_eq!(count(&runtime, "navigation.link_exited"), 1);
    assert_eq!(count(&runtime, "navigation.arrived"), 1);
}

#[test]
fn stacked_link_holds_upper_floor_for_a_nearby_goal() {
    check_upper_floor_hold(go([1.03125, 3., 1.], json!({"speed":1,"avoidance":true})));
}

#[test]
fn stacked_link_holds_upper_floor_for_a_shortened_approach() {
    check_upper_floor_hold(go(
        [1.5, 3., 1.],
        json!({"speed":1,"avoidance":true,"stopping_distance":0.46875}),
    ));
}

#[test]
fn stacked_link_at_zero_speed_stays_on_the_lower_floor() {
    let path = go(UPPER, json!({"speed":0,"avoidance":true}));
    let dir = stacked_floors(vec![agent("walker", LOWER, path)], &[]);
    let mut runtime = start(&dir);
    for _ in 0..5 {
        tick(&mut runtime);
        assert_eq!(pos(&runtime, "walker"), LOWER);
    }
    assert_eq!(count(&runtime, "navigation.link_entered"), 1);
    assert_eq!(count(&runtime, "navigation.link_exited"), 0);
    assert_eq!(count(&runtime, "navigation.arrived"), 0);
}

#[test]
fn stacked_link_keeps_its_speed_limit_after_an_overlay_replan() {
    let path = go(UPPER, json!({"speed":1,"avoidance":true}));
    let walker = agent("walker", [0.25, 0., 1.], path);
    let dir = stacked_floors(vec![walker], &[]);
    let mut runtime = start(&dir);
    tick(&mut runtime);
    assert_eq!(count(&runtime, "navigation.link_entered"), 0);
    change::<OffMeshLink>(&mut runtime, "lift", |link| link.cost += 1.);
    check_climb(&mut runtime, 3.);
    assert_eq!(count(&runtime, "navigation.repathed"), 2);
}

#[test]
fn stacked_link_brakes_to_an_interpolated_stop_without_reporting_exit() {
    let path = go(
        UPPER,
        json!({"speed":1,"avoidance":true,"deceleration":2,"stopping_distance":1}),
    );
    let dir = stacked_floors(vec![agent("walker", LOWER, path)], &[]);
    check_climb(&mut start(&dir), 2.);
}

#[test]
fn stacked_link_bounds_a_smart_object_walk() {
    let mut walker = agent("walker", LOWER, json!({"speed":1,"avoidance":true}));
    walker["components"]["custom"]["engine.StateTreeAgent"] =
        json!({"version":1,"data":{"graph":"use"}});
    let bench = one(
        "bench",
        UPPER,
        "engine.SmartObject",
        json!({"slots":[{"name":"desk","offset":[0,0,0],"tags":["work"],"behavior":"type"}]}),
    );
    let dir = stacked_floors(vec![walker, bench], &[("use", use_graph())]);
    let mut runtime = start(&dir);
    for _ in 0..12 {
        tick(&mut runtime);
    }
    let height = pos(&runtime, "walker")[1];
    assert!((0.5..=1.20001).contains(&height), "height {height}");
    assert_eq!(count(&runtime, "navigation.link_entered"), 1);
    assert_eq!(count(&runtime, "navigation.link_exited"), 0);
    assert_eq!(count(&runtime, "navigation.arrived"), 0);
}

#[test]
fn origin_rebase_keeps_link_and_carving_in_absolute_mesh_space() {
    let dir = plain(
        ISLANDS,
        vec![
            one(
                "link",
                [3.75, 0., 5.],
                "engine.OffMeshLink",
                json!({"navmesh":"nav","end":[6.25,0,5]}),
            ),
            one(
                "box",
                [1., 0., 1.],
                "engine.NavigationObstacle",
                json!({"navmesh":"nav","half_extents":[0.5,1,0.5]}),
            ),
        ],
    );
    let mut runtime = start(&dir);
    let world = runtime.app_mut().world_mut();
    let before = navigation_map(world, "nav").unwrap();
    assert!(before.overlay.blocked_polygons() > 0);
    engine_project::world::coordinates::rebase_now(world, [128., 0., 0.]).unwrap();
    let after = navigation_map(world, "nav").unwrap();
    assert_eq!(
        after.overlay.blocked_polygons(),
        before.overlay.blocked_polygons()
    );
    assert_eq!(after.overlay.revision(), before.overlay.revision());
}

#[test]
fn an_invalidated_path_that_exceeds_the_agent_budget_stops_and_reports_once() {
    // The point budget also counts portal crossings. Start in adjacent half-unit
    // cells, then carve the target's cell so it projects onto the far side.
    let target = [1.875, 0., 5.25];
    for (avoidance, controlled) in [(false, false), (true, false), (false, true)] {
        let mut walker = agent(
            "walker",
            [1., if controlled { 1. } else { 0. }, 5.25],
            go(
                target,
                json!({"avoidance":avoidance,"query":{"max_points":2}}),
            ),
        );
        let mut entities = vec![one(
            "block",
            [1.65, 0., 5.25],
            "engine.NavigationObstacle",
            json!({"navmesh":"nav","half_extents":[0.1,1,2],"enabled":false}),
        )];
        if controlled {
            let custom = &mut walker["components"]["custom"];
            custom["engine.CharacterController3D"] = json!({"version":1,"data":{}});
            custom["engine.PhysicsBody3D"] = json!({"version":1,"data":{
                "motion":"kinematic","shape":"capsule","radius":0.3,"half_height":0.5}});
            entities.push(one(
                "physics",
                [0.; 3],
                "engine.PhysicsSettings",
                json!({"gravity_3d":[0,0,0]}),
            ));
        }
        entities.push(walker);
        let dir = plain(OPEN, entities);
        let mut runtime = start(&dir);
        tick(&mut runtime);
        let before = pos(&runtime, "walker");
        assert!(
            before[0] > 1. && before[0] < 1.5,
            "avoidance={avoidance}, controlled={controlled}, before={before:?}"
        );
        assert_eq!(count(&runtime, "navigation.failed"), 0);
        change::<NavigationObstacle>(&mut runtime, "block", |o| o.enabled = true);
        for _ in 0..20 {
            tick(&mut runtime);
            assert_eq!(
                pos(&runtime, "walker"),
                before,
                "avoidance={avoidance}, controlled={controlled}"
            );
        }
        assert_eq!(count(&runtime, "navigation.failed"), 1);
        assert_eq!(count(&runtime, "navigation.arrived"), 0);
        let map = navigation_map(runtime.app_mut().world_mut(), "nav").unwrap();
        let detour = map
            .mesh
            .find_route(before, target, QuerySettings::default(), Some(&map.overlay))
            .unwrap();
        assert!(matches!(detour.path, NavPath::Reached { points, .. } if points.len() > 2));
    }
}

#[test]
fn turn_rate_holds_the_agent_while_it_turns() {
    let data = json!({"speed":2,"turn_rate":90,"waypoints":[[3,0,1],[3,0,3]]});
    let dir = plain(OPEN, vec![agent("a", [1., 0., 1.], data)]);
    let mut runtime = start(&dir);
    let mut turning = 0;
    for _ in 0..60 {
        let before = pos(&runtime, "a");
        tick(&mut runtime);
        let after = pos(&runtime, "a");
        if before == after && (before[0] - 3.).abs() < 1e-3 && before[2] < 1.001 {
            turning += 1;
        }
    }
    assert!((9..=10).contains(&turning), "{turning}");
    assert!(at(pos(&runtime, "a"), [3., 3.]));
}

#[test]
fn a_character_controller_follows_its_navigation_path() {
    let custom = json!({
        "engine.NavigationAgent":{"version":1,"data":go([8., 0., 5.], json!({"speed":3}))},
        "engine.PhysicsBody3D":{"version":1,"data":{"motion":"kinematic","shape":"capsule","radius":0.3,"half_height":0.5}},
        "engine.CharacterController3D":{"version":1,"data":{}}
    });
    let dir = plain(
        OPEN,
        vec![
            one(
                "physics",
                [0.; 3],
                "engine.PhysicsSettings",
                json!({"gravity_3d":[0,0,0]}),
            ),
            entity("hero", [2., 1., 5.], custom),
        ],
    );
    let mut runtime = start(&dir);
    for _ in 0..60 {
        tick(&mut runtime);
    }
    let p = pos(&runtime, "hero");
    assert!(at(p, [8., 5.]), "{p:?}");
    assert!(
        (p[1] - 1.).abs() < 0.05,
        "physics keeps the pose height: {p:?}"
    );
    let hero = runtime.entity("hero").unwrap();
    let controller = runtime
        .app()
        .world()
        .get::<engine_project::simulation::physics::CharacterController3D>(hero)
        .unwrap();
    assert_eq!(controller.desired_velocity, [0.; 3]);
    assert_eq!(count(&runtime, "navigation.arrived"), 1);
}

#[test]
fn a_query_for_a_missing_navmesh_does_not_fail_later_steps() {
    let dir = plain(
        OPEN,
        vec![agent("a", [1., 0., 5.], go([9., 0., 5.], json!({})))],
    );
    let mut runtime = start(&dir);
    tick(&mut runtime);
    assert!(navigation_map(runtime.app_mut().world_mut(), "missing").is_err());
    tick(&mut runtime);
    navigation_map(runtime.app_mut().world_mut(), "nav").unwrap();
}

/// A state tree that walks to a smart object tagged `work` and uses it.
fn use_graph() -> Value {
    let node = |id: &str, ty: &str, p: Value| json!({"id":id,"node_type":ty,"params":p});
    let edge = |from: &str, port: &str, to: &str, to_port: &str| json!({"from":{"node":from,"port":port},"to":{"node":to,"port":to_port}});
    let params =
        json!({"tags":["work"],"duration":0,"arrive_distance":0.8,"walk":true,"navmesh":"nav"});
    json!({"version":1,"kind":"state_tree","variables":[],
        "nodes":[
            {"id":"root","node_type":"root"},
            node("use","state",json!({})),
            node("task","native_task",json!({"name":"engine.use_smart_object","params":params}))],
        "edges":[
            edge("root","children","use","parent"),
            edge("use","tasks","task","owner")]})
}

#[test]
fn smart_object_walking_uses_links_obstacles_and_avoidance() {
    let mut walker = agent("walker", [1., 0., 4.5], json!({"speed":2,"avoidance":true}));
    walker["components"]["custom"]["engine.StateTreeAgent"] =
        json!({"version":1,"data":{"graph":"use"}});
    let entities = vec![
        one(
            "bench",
            [10., 0., 3.],
            "engine.SmartObject",
            json!({"slots":[{"name":"desk","offset":[0,0,1.5],"tags":["work"],"behavior":"type"}]}),
        ),
        walker,
        agent(
            "stander",
            [8., 0., 4.9],
            go([8., 0., 4.9], json!({"avoidance":true})),
        ),
        one(
            "block",
            [2.25, 0., 4.5],
            "engine.NavigationObstacle",
            json!({"navmesh":"nav","half_extents":[0.25,1,1]}),
        ),
        one(
            "link",
            [3.75, 0., 4.5],
            "engine.OffMeshLink",
            json!({"navmesh":"nav","end":[6.25,0,4.5]}),
        ),
    ];
    let dir = project(ISLANDS, (vec![], vec![]), &[("use", use_graph())], entities);
    let mut runtime = start(&dir);
    let mut closest = f32::MAX;
    for _ in 0..150 {
        tick(&mut runtime);
        let (w, s) = (pos(&runtime, "walker"), pos(&runtime, "stander"));
        assert!(!inside(w, [2., 2.5], [3.5, 5.5]), "{w:?}");
        closest = closest.min((w[0] - s[0]).hypot(w[2] - s[2]));
    }
    let w = pos(&runtime, "walker");
    assert!((w[0] - 10.).hypot(w[2] - 4.5) <= 0.8, "{w:?}");
    assert!(closest >= 0.8 - 1e-3, "{closest}");
    assert_eq!(count(&runtime, "navigation.link_entered"), 1);
}

#[test]
fn a_query_mesh_that_cannot_load_does_not_stop_the_simulation() {
    let dir = plain(
        OPEN,
        vec![agent("a", [1., 0., 5.], go([9., 0., 5.], json!({})))],
    );
    let mut runtime = start(&dir);
    assert!(navigation_map(runtime.app_mut().world_mut(), "missing").is_err());
    for _ in 0..10 {
        tick(&mut runtime);
    }
    assert!(pos(&runtime, "a")[0] > 2., "{:?}", pos(&runtime, "a"));
    assert!(navigation_map(runtime.app_mut().world_mut(), "nav").is_ok());
}

#[test]
fn a_character_controller_stops_when_its_only_route_is_sealed() {
    let custom = json!({
        "engine.NavigationAgent":{"version":1,"data":go([8., 0., 5.], json!({"speed":3}))},
        "engine.PhysicsBody3D":{"version":1,"data":{"motion":"kinematic","shape":"capsule","radius":0.3,"half_height":0.5}},
        "engine.CharacterController3D":{"version":1,"data":{}}
    });
    let dir = plain(
        OPEN,
        vec![
            one(
                "physics",
                [0.; 3],
                "engine.PhysicsSettings",
                json!({"gravity_3d":[0,0,0]}),
            ),
            entity("hero", [2., 1., 5.], custom),
            one(
                "wall",
                [6.5, 0., 5.],
                "engine.NavigationObstacle",
                json!({"navmesh":"nav","half_extents":[0.25,1,6],"enabled":false}),
            ),
        ],
    );
    let mut runtime = start(&dir);
    for _ in 0..5 {
        tick(&mut runtime);
    }
    change::<NavigationObstacle>(&mut runtime, "wall", |o| o.enabled = true);
    for _ in 0..3 {
        tick(&mut runtime);
    }
    assert_eq!(count(&runtime, "navigation.failed"), 1);
    let hero = runtime.entity("hero").unwrap();
    let controller = runtime
        .app()
        .world()
        .get::<engine_project::simulation::physics::CharacterController3D>(hero)
        .unwrap();
    assert_eq!(controller.desired_velocity, [0.; 3]);
    let stopped = pos(&runtime, "hero");
    for _ in 0..10 {
        tick(&mut runtime);
    }
    let p = pos(&runtime, "hero");
    assert!(at(p, [stopped[0], stopped[2]]), "{stopped:?} {p:?}");
}

#[test]
fn every_walker_replans_within_the_shared_query_budget_and_new_targets_go_first() {
    // Each plan reserves over 65536 of the 1000000 operations of a sync, so only about
    // fifteen of the twenty walkers can plan in one.
    let target = |i: usize| [9., 0., 0.5 + 0.4 * i as f32];
    let slow = json!({"speed":0.1,"query":{"max_expansions":65536}});
    let ids: Vec<String> = (0..20).map(|i| format!("w{i:02}")).collect();
    let mut entities: Vec<Value> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| agent(id, [1., 0., target(i)[2]], slow.clone()))
        .collect();
    entities.push(one(
        "crate",
        [5., 0., 9.5],
        "engine.NavigationObstacle",
        json!({"navmesh":"nav","half_extents":[0.2,1,0.2]}),
    ));
    let dir = plain(OPEN, entities);
    let mut runtime = start(&dir);
    for batch in [0..10, 10..20] {
        for i in batch {
            change::<NavigationAgent>(&mut runtime, &ids[i], |a| {
                a.navmesh = Some("nav".into());
                a.target = Some(target(i));
            });
        }
        tick(&mut runtime);
    }
    tick(&mut runtime);
    assert_eq!(count(&runtime, "navigation.failed"), 0);
    runtime
        .app_mut()
        .world_mut()
        .resource_mut::<Log>()
        .1
        .clear();
    for step in 0..8 {
        let before: Vec<_> = ids.iter().map(|id| pos(&runtime, id)).collect();
        let z = if step % 2 == 0 { 8.5 } else { 9.5 };
        change::<Transform>(&mut runtime, "crate", |t| t.position[2] = z);
        if step == 3 {
            change::<NavigationAgent>(&mut runtime, "w19", |a| a.target = Some([9., 0., 1.]));
        }
        tick(&mut runtime);
        let moving = ids
            .iter()
            .zip(before)
            .filter(|(id, at)| pos(&runtime, id) != *at)
            .count();
        assert!(
            (1..=15).contains(&moving),
            "{moving} walked on a changed overlay"
        );
    }
    assert_eq!(count(&runtime, "navigation.failed"), 0);
    for id in &ids {
        let walker = runtime.entity(id).unwrap();
        let log = &runtime.app().world().resource::<Log>().1;
        assert!(
            log.iter()
                .any(|(e, name)| *e == walker && name == "navigation.repathed"),
            "{id} never replanned"
        );
    }
}

#[test]
fn controller_and_avoidance_brake_through_a_short_final_approach() {
    use engine_project::simulation::physics::CharacterController3D;
    for controlled in [true, false] {
        let mut walker = agent(
            "walker",
            [2., if controlled { 1. } else { 0. }, 5.],
            go(
                [2.08, 0., 5.],
                json!({"avoidance": !controlled, "deceleration":4}),
            ),
        );
        let mut entities = Vec::new();
        if controlled {
            let custom = &mut walker["components"]["custom"];
            custom["engine.CharacterController3D"] = json!({"version":1,"data":{}});
            custom["engine.PhysicsBody3D"] = json!({"version":1,"data":{
                "motion":"kinematic","shape":"capsule","radius":0.3,"half_height":0.5}});
            entities.push(one(
                "physics",
                [0.; 3],
                "engine.PhysicsSettings",
                json!({"gravity_3d":[0,0,0]}),
            ));
        }
        entities.push(walker);
        let dir = plain(OPEN, entities);
        let mut runtime = start(&dir);
        let walker = runtime.entity("walker").unwrap();
        let mut speed = 0.;
        for _ in 0..12 {
            let before = pos(&runtime, "walker");
            tick(&mut runtime);
            let p = pos(&runtime, "walker");
            let next = if controlled {
                let v = runtime
                    .app()
                    .world()
                    .get::<CharacterController3D>(walker)
                    .unwrap()
                    .desired_velocity;
                v[0].hypot(v[2])
            } else {
                (p[0] - before[0]).hypot(p[2] - before[2]) / 0.1
            };
            assert!(
                speed - next <= 0.401,
                "controlled={controlled}, {speed} to {next}"
            );
            speed = next;
        }
        let p = pos(&runtime, "walker");
        assert!(
            p[0] > 2. && (p[0] - 2.08).hypot(p[2] - 5.) <= 0.0501,
            "{p:?}"
        );
        assert!(speed < 1e-4);
        assert_eq!(count(&runtime, "navigation.arrived"), 1);
    }
}

#[test]
fn a_deferred_walker_on_an_older_mesh_gets_the_next_available_sync() {
    let slow = json!({"speed":0.1,"query":{"max_expansions":65536}});
    let mut entities: Vec<_> = (0..15)
        .map(|i| {
            agent(
                &format!("new{i}"),
                [1., 0., 3.],
                go([9., 0., 3.], slow.clone()),
            )
        })
        .collect();
    entities.push(agent("veteran", [1., 0., 5.], slow));
    for (id, mesh) in [("a", "old"), ("b", "nav")] {
        entities.push(one(
            id,
            [5., 0., 9.5],
            "engine.NavigationObstacle",
            json!({"navmesh":mesh,"half_extents":[0.2,1,0.2]}),
        ));
    }
    let dir = plain(OPEN, entities);
    let path = dir.path().join("project.json");
    let mut manifest: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    fs::copy(
        dir.path().join("navigation.json"),
        dir.path().join("old.json"),
    )
    .unwrap();
    manifest["assets"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"old","kind":"navigation","path":"old.json"}));
    fs::write(path, manifest.to_string()).unwrap();
    let mut runtime = start(&dir);
    for i in 0..8 {
        change::<Transform>(&mut runtime, "a", |t| t.position[2] = 8. + i as f32 * 0.1);
        tick(&mut runtime);
    }
    change::<NavigationAgent>(&mut runtime, "veteran", |a| {
        a.navmesh = Some("old".into());
        a.target = Some([9., 0., 5.]);
    });
    tick(&mut runtime);
    let before = pos(&runtime, "veteran");
    assert!(before[0] > 1.);
    // Fifteen plans fit. The sixteenth must run ahead of newly invalidated routes.
    change::<Transform>(&mut runtime, "a", |t| t.position[2] = 9.);
    for z in [8., 9.] {
        change::<Transform>(&mut runtime, "b", |t| t.position[2] = z);
        tick(&mut runtime);
    }
    assert!(
        pos(&runtime, "veteran")[0] > before[0],
        "deferred behind a lower mesh revision"
    );
    assert_eq!(count(&runtime, "navigation.failed"), 0);
}
