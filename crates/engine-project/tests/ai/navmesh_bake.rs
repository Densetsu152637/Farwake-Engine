//! Navmesh bakes from scene geometry, modifier volumes and generated links.
use bevy_ecs::prelude::*;
use engine_project::Result;
use engine_project::simulation::*;
use engine_project::*;
use serde_json::{Value, json};
use std::fs;

fn settings() -> BakeSettings {
    BakeSettings {
        cell_size: 0.25,
        agent_radius: 0.,
        ..Default::default()
    }
}
fn entity(id: &str, position: [f32; 3], components: Value) -> Value {
    let mut all = json!({"Transform":{"position":position}});
    all.as_object_mut()
        .unwrap()
        .extend(components.as_object().unwrap().clone());
    json!({"id":id,"name":id,"components":all})
}
fn body(id: &str, position: [f32; 3], data: Value) -> Value {
    let mut data = data;
    if data.get("motion").is_none() {
        data["motion"] = json!("fixed");
    }
    entity(
        id,
        position,
        json!({"custom":{"engine.PhysicsBody3D":{"version":1,"data":data}}}),
    )
}
/// A 10 x 10 floor collider with its top at y = 0.
fn floor() -> Value {
    body("floor", [5., -0.5, 5.], json!({"half_extents":[5,0.5,5]}))
}
/// Writes a project whose assets include a unit quad-box mesh and a navigation document path.
fn project(entities: Vec<Value>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let v = |x: f32, y: f32, z: f32| json!({"position":[x,y,z],"uv":[0,0],"color":[1,1,1,1]});
    // A vertical wall quad, one unit long along z.
    let wall = json!({"vertices":[v(0.,0.,-0.5),v(0.,0.,0.5),v(0.,1.,0.5),v(0.,1.,-0.5)],
        "indices":[0,1,2,0,2,3]});
    fs::write(dir.path().join("wall.mesh"), wall.to_string()).unwrap();
    // The asset must exist before a test writes the baked document over it.
    let placeholder = NavMeshDocument {
        version: 1,
        input: BakeInput {
            vertices: vec![[0., 0., 0.], [1., 0., 0.], [1., 0., 1.], [0., 0., 1.]],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
            obstacles: vec![],
            settings: BakeSettings::default(),
        },
    };
    fs::write(
        dir.path().join("navigation.json"),
        serde_json::to_vec(&placeholder).unwrap(),
    )
    .unwrap();
    fs::write(
        dir.path().join("project.json"),
        json!({"schema":1,"name":"bake","startup_scene":"scene.json","assets":[
            {"id":"wall","kind":"mesh","path":"wall.mesh"},
            {"id":"nav","kind":"navigation","path":"navigation.json"}]})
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
fn load(dir: &tempfile::TempDir) -> Project {
    Project::load(dir.path().join("project.json")).unwrap()
}
fn collect(entities: Vec<Value>, settings: BakeSettings) -> Result<NavMeshDocument> {
    let dir = project(entities);
    navigation_from_scene(&load(&dir), settings, vec![])
}
fn mesh(entities: Vec<Value>, settings: BakeSettings) -> std::sync::Arc<NavMesh> {
    collect(entities, settings).unwrap().bake().unwrap()
}
/// The path from (1, 0, 5) to (9, 0, 5).
fn path(mesh: &NavMesh) -> Vec<[f32; 3]> {
    match mesh
        .find_path(
            [1., 0., 5.],
            [9., 0., 5.],
            QuerySettings {
                max_distance: 0.5,
                max_expansions: 65_536,
                ..Default::default()
            },
        )
        .unwrap()
    {
        NavPath::Reached { points, .. } => points,
        other => panic!("{other:?}"),
    }
}
/// Whether any sample of the path lies strictly inside the XZ rectangle.
fn crosses(path: &[[f32; 3]], x: [f32; 2], z: [f32; 2]) -> bool {
    path.windows(2).any(|w| {
        (0..=400).any(|i| {
            let t = i as f32 / 400.;
            let px = w[0][0] + (w[1][0] - w[0][0]) * t;
            let pz = w[0][2] + (w[1][2] - w[0][2]) * t;
            px > x[0] && px < x[1] && pz > z[0] && pz < z[1]
        })
    })
}

#[test]
fn a_transformed_mesh_wall_and_a_transformed_collider_wall_are_walked_around() {
    // The mesh wall is 1 long before its parent-scaled transform makes it 6 long at x = 3.
    let mesh_wall = json!({"id":"mesh-wall","name":"mesh-wall","parent":"holder","components":{
        "Transform":{"position":[0,0,0],"scale":[1,1,3]},"MeshRenderer":{"mesh":"wall"}}});
    let holder = json!({"id":"holder","name":"holder","components":{
        "Transform":{"position":[3,0,5],"scale":[1,1,2]}}});
    // The collider wall is turned a quarter so its long half extent lies along z at x = 7.
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let mut collider = body(
        "collider-wall",
        [7., 1., 5.],
        json!({"half_extents":[3,1,0.1]}),
    );
    collider["components"]["Transform"]["rotation"] = json!([0, half, 0, half]);
    let open = mesh(vec![floor()], settings());
    assert!(crosses(&path(&open), [2.9, 3.1], [2., 8.]));
    let walled = path(&mesh(
        vec![floor(), holder, mesh_wall, collider],
        settings(),
    ));
    assert!(!crosses(&walled, [2.99, 3.01], [2., 8.]), "{walled:?}");
    assert!(!crosses(&walled, [6.95, 7.05], [2., 8.]), "{walled:?}");
}

#[test]
fn every_collider_shape_shapes_the_mesh_and_sensors_do_not() {
    let at = [5., 0.4, 5.];
    let points = json!([
        [-1, -0.5, -1],
        [1, -0.5, -1],
        [1, -0.5, 1],
        [-1, -0.5, 1],
        [-1, 0.5, -1],
        [1, 0.5, -1],
        [1, 0.5, 1],
        [-1, 0.5, 1]
    ]);
    let shapes = [
        ("box", json!({"shape":"box","half_extents":[1,0.5,1]})),
        ("ball", json!({"shape":"ball","radius":1})),
        (
            "capsule",
            json!({"shape":"capsule","radius":0.8,"half_height":0.3}),
        ),
        (
            "cylinder",
            json!({"shape":"cylinder","radius":1,"half_height":0.5}),
        ),
        ("hull", json!({"shape":"convex_hull","points":points})),
        (
            "trimesh",
            json!({"shape":"trimesh","vertices":[[0,-0.5,-1],[0,-0.5,1],[0,0.6,1],[0,0.6,-1]],
                "indices":[[0,1,2],[0,2,3]]}),
        ),
        (
            "heightfield",
            json!({"shape":"heightfield","heights":[0,0,0, 0,1,0, 0,0,0],
                "heightfield_rows":3,"heightfield_columns":3,"heightfield_scale":[2,1.5,2]}),
        ),
        (
            "compound",
            json!({"shape":"compound","parts":[{"shape":"box","half_extents":[0.2,0.5,1]}]}),
        ),
    ];
    let open = mesh(vec![floor()], settings());
    let floor_cells = |m: &NavMesh| {
        m.polygon_corners()
            .filter(|c| c.iter().all(|p| p[1].abs() < 0.01))
            .count()
    };
    for (name, data) in shapes {
        let shaped = mesh(vec![floor(), body(name, at, data.clone())], settings());
        assert!(floor_cells(&shaped) < floor_cells(&open), "{name}");
        let mut sensor = data;
        sensor["material"] = json!({"sensor":true});
        let ignored = mesh(vec![floor(), body(name, at, sensor)], settings());
        assert!(
            ignored.polygon_corners().eq(open.polygon_corners()),
            "{name} sensor"
        );
    }
}

#[test]
fn solid_undersides_limit_headroom_without_becoming_floors() {
    let query = QuerySettings {
        max_distance: 0.01,
        ..Default::default()
    };
    // The slab extends beyond the floor, so no side wall can block the lower lane.
    for (center, scale, bottom, top, clear) in [
        (2., [1., 1., 1.], 1.5, 2.5, false),
        (2.3, [1., 1., 1.], 1.8, 2.8, true),
        (2.5, [1., 1., 1.], 2., 3., true),
        // A thick mirrored slab would allow a spurious walkable layer on its underside.
        (3., [-1., 3., 1.], 1.5, 4.5, false),
    ] {
        let mut slab = body("slab", [5., center, 5.], json!({"half_extents":[6,0.5,6]}));
        slab["components"]["Transform"]["scale"] = json!(scale);
        let document = collect(vec![floor(), slab], settings()).unwrap();
        let bytes = serde_json::to_vec(&document).unwrap();
        let restored: NavMeshDocument = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(serde_json::to_vec(&restored).unwrap(), bytes);
        let baked = restored.bake().unwrap();
        let floor_at = |y| baked.nearest([5., y, 5.], query).unwrap().is_some();
        assert!(floor_at(top), "missing slab top at {top}");
        assert!(!floor_at(bottom), "walkable underside at {bottom}");
        assert_eq!(floor_at(0.), clear, "headroom {bottom} under slab at {top}");
    }
}

#[test]
fn scene_trimesh_floors_are_walkable_in_both_windings() {
    // The two triangles of this square intentionally face in opposite directions.
    let surface = body(
        "surface",
        [0.; 3],
        json!({"shape":"trimesh","vertices":[[0,0,0],[1,0,0],[1,0,1],[0,0,1]],
            "indices":[[0,1,2],[0,3,2]]}),
    );
    let baked = mesh(vec![surface], settings());
    assert_eq!(baked.polygon_count(), 16);
}

#[test]
fn heightfield_holes_must_name_a_cell() {
    let field = |holes: Value| {
        body(
            "field",
            [5., 2., 5.],
            json!({"shape":"heightfield","heights":[0,0,0,0],
            "heightfield_rows":2,"heightfield_columns":2,"heightfield_scale":[2,1,2],
            "heightfield_holes":holes}),
        )
    };
    let valid = collect(vec![floor(), field(json!([0]))], settings()).unwrap();
    let intact = collect(vec![floor(), field(json!([]))], settings()).unwrap();
    assert_eq!(
        intact.input.triangles.len(),
        valid.input.triangles.len() + 2
    );
    let error = collect(vec![floor(), field(json!([1]))], settings()).unwrap_err();
    assert_eq!(error.diagnostics[0].code, "simulation.invalid");
    assert!(error.to_string().contains("heightfield_holes"));
}

#[test]
fn modifier_volumes_change_the_area_and_exclude_geometry() {
    let mut areas = settings();
    areas.areas = vec![AreaDefinition {
        id: 3,
        cost: 20.,
        blocked: false,
    }];
    areas.area_volumes = vec![AreaVolume {
        area: 3,
        min: [4., -1., 2.],
        max: [6., 1., 8.],
    }];
    let changed = mesh(vec![floor()], areas);
    let in_area = (0..changed.polygon_count())
        .filter(|&i| changed.polygon_area(i) == Some(3))
        .count();
    assert_eq!(in_area, 8 * 24);
    assert!(!crosses(&path(&changed), [4.1, 5.9], [2.1, 7.9]));
    let mut excluding = settings();
    excluding.exclude_volumes = vec![Obstacle {
        min: [4., -1., 2.],
        max: [6., 1., 8.],
    }];
    let open = mesh(vec![floor()], settings());
    let excluded = mesh(vec![floor()], excluding);
    assert_eq!(excluded.polygon_count(), open.polygon_count() - 8 * 24);
    assert!(!crosses(&path(&excluded), [4.01, 5.99], [2.01, 7.99]));
}

#[test]
fn scene_geometry_over_each_bake_limit_is_a_typed_error() {
    // Scene components hold at most 64 KiB, so several bodies add up to each limit.
    let bodies = |count: usize, data: Value| {
        (0..count)
            .map(|i| body(&format!("body-{i}"), [0.; 3], data.clone()))
            .collect::<Vec<_>>()
    };
    let code = |result: Result<NavMeshDocument>| result.unwrap_err().diagnostics[0].code.clone();
    // 11 x 6,000 vertices exceed the vertex limit with only 11 triangles.
    let cloud = json!({"shape":"trimesh","vertices":vec![[0, 0, 0]; 6000],"indices":[[0,1,2]]});
    assert_eq!(
        code(collect(bodies(11, cloud), settings())),
        "navigation.capacity"
    );
    // 2 x 19,602 triangles exceed the triangle limit with only 20,000 vertices.
    let field = json!({"shape":"heightfield","heights":vec![0; 10_000],
        "heightfield_rows":100,"heightfield_columns":100,"heightfield_scale":[10,1,10]});
    assert_eq!(
        code(collect(bodies(2, field), settings())),
        "navigation.capacity"
    );
    let dir = project(vec![floor()]);
    let obstacles = vec![
        Obstacle {
            min: [0.; 3],
            max: [1.; 3],
        };
        4097
    ];
    let result = navigation_from_scene(&load(&dir), settings(), obstacles);
    assert_eq!(code(result), "navigation.capacity");
}

fn authored_corridor() -> Value {
    json!({
        "version": 1,
        "input": {
            "vertices": [[0,0,0], [101,0,0], [101,0,3], [0,0,3]],
            "triangles": [[0,1,2], [0,2,3]],
            "settings": {"cell_size":1, "agent_radius":0}
        }
    })
}

#[test]
fn authored_triangle_shared_edge_preserves_legacy_corridors() {
    let document: NavMeshDocument = serde_json::from_value(authored_corridor()).unwrap();
    let mesh = document.bake().unwrap();
    let query = QuerySettings {
        max_distance: 0.0001,
        ..Default::default()
    };
    let rows = [0.5, 1.5, 2.5].map(|z| {
        let gaps: Vec<_> = (0..101)
            .filter(|&x| {
                mesh.nearest([x as f32 + 0.5, 0., z], query)
                    .unwrap()
                    .is_none()
            })
            .collect();
        let path = mesh.find_path([0.5, 0., z], [100.5, 0., z], query).unwrap();
        let NavPath::Reached { polygons, .. } = path else {
            panic!("missing corridor at z={z}");
        };
        (gaps, polygons)
    });
    // Recorded on main (40a8a4cd). Each row takes a two-cell detour.
    let expected = [
        (vec![23, 24, 25, 26, 27, 28], 103),
        (vec![45, 61, 62, 63, 64], 103),
        (vec![90, 91], 103),
    ];
    assert_eq!((mesh.polygon_count(), rows), (290, expected));
}

#[test]
fn new_bake_options_retain_the_full_shared_edge() {
    for (key, value) in [
        ("areas", json!([{"id":0}])),
        (
            "area_volumes",
            json!([{"area":0,"min":[0,-1,0],"max":[1,1,1]}]),
        ),
        ("exclude_volumes", json!([{"min":[-2,-1,0],"max":[-1,1,1]}])),
        ("solid_walls", json!(true)),
        ("downward_faces_block_only", json!(true)),
        ("links", json!({})),
    ] {
        let mut source = authored_corridor();
        source["input"]["settings"][key] = value;
        if key == "downward_faces_block_only" {
            // Wind the same two triangles upwards for the one-sided bake.
            source["input"]["triangles"] = json!([[2, 1, 0], [3, 2, 0]]);
        }
        let document: NavMeshDocument = serde_json::from_value(source).unwrap();
        assert_eq!(document.bake().unwrap().polygon_count(), 303, "{key}");
    }
}

#[test]
fn authored_triangle_exact_headroom_preserves_legacy_layer() {
    let document: NavMeshDocument = serde_json::from_value(json!({
        "version": 1,
        "input": {
            "vertices": [
                [0,0,0], [12,0,0], [12,0,12], [0,0,12],
                [0,1.8,0], [12,1.8,0], [12,1.8,12], [0,1.8,12]
            ],
            "triangles": [[0,1,2], [0,2,3], [4,5,6], [4,6,7]],
            "settings": {"cell_size":12, "agent_radius":0}
        }
    }))
    .unwrap();
    let baked = document.bake().unwrap();
    let heights: Vec<_> = baked
        .polygon_corners()
        .map(|corners| corners.map(|point| point[1]))
        .collect();
    let query = QuerySettings {
        max_distance: 0.01,
        ..Default::default()
    };
    let lower_walkable = baked.nearest([6., 0., 6.], query).unwrap().is_some();
    // The v1 bake on main stores the upper quad one f32 step below 1.8 m.
    // The default agent therefore cannot occupy the lower layer.
    let legacy_height = f32::from_bits(0x3fe6_6665);
    assert_eq!((heights, lower_walkable), (vec![[legacy_height; 4]], false));
}

#[test]
fn authored_triangle_documents_bake_identically() {
    let input = BakeInput {
        vertices: vec![[0., 0., 0.], [10., 0., 0.], [10., 0., 10.], [0., 0., 10.]],
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        obstacles: vec![Obstacle {
            min: [4., -1., 3.],
            max: [6., 3., 7.],
        }],
        settings: BakeSettings::default(),
    };
    let text = serde_json::to_string(&NavMeshDocument { version: 1, input }).unwrap();
    for added in [
        "areas",
        "area_volumes",
        "exclude_volumes",
        "solid_walls",
        "downward_faces_block_only",
        "links",
    ] {
        assert!(!text.contains(added), "{added}");
    }
    let baked = serde_json::from_str::<NavMeshDocument>(&text)
        .unwrap()
        .bake()
        .unwrap();
    // 40 x 40 cells of 0.25, eroded by one cell at the rim and around the 8 x 16 obstacle.
    assert_eq!(baked.polygon_count(), 38 * 38 - 10 * 18);
    // The cells themselves, in polygon order: rim cells 0 and 39 and the grown obstacle
    // (x 15..=24, z 11..=28) are missing.
    let cells = (1..39).flat_map(|x| (1..39).map(move |z| (x, z)));
    let expected: Vec<[[f32; 3]; 4]> = cells
        .filter(|(x, z)| !((15..=24).contains(x) && (11..=28).contains(z)))
        .map(|(x, z)| {
            let corner = |dx: i32, dz: i32| [(x + dx) as f32 * 0.25, 0., (z + dz) as f32 * 0.25];
            [corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1)]
        })
        .collect();
    assert_eq!(baked.polygon_corners().collect::<Vec<_>>(), expected);
    assert!(baked.generated_links().is_empty());
    assert_eq!(
        baked
            .find_path([1., 0., 1.], [9., 0., 1.], QuerySettings::default())
            .unwrap(),
        NavPath::Reached {
            points: vec![[1., 0., 1.], [9., 0., 1.]],
            polygons: 33
        }
    );
    // Between the cells beside the obstacle there is one shortest corridor, under it.
    assert_eq!(
        baked
            .find_path(
                [3.625, 0., 2.875],
                [6.375, 0., 2.875],
                QuerySettings::default()
            )
            .unwrap(),
        NavPath::Reached {
            points: vec![
                [3.625, 0., 2.875],
                [3.75, 0., 2.75],
                [6.25, 0., 2.75],
                [6.375, 0., 2.875]
            ],
            polygons: 14
        }
    );
}

#[test]
fn geometry_under_a_mover_or_a_moving_body_is_left_out_of_the_bake() {
    let open = mesh(vec![floor()], settings());
    for (name, component) in [
        ("engine.NavigationAgent", json!({})),
        ("engine.PhysicsBody3D", json!({"motion":"dynamic"})),
    ] {
        let mut custom = json!({});
        custom[name] = json!({"version":1,"data":component});
        let parent = entity("walker", [5., 0., 5.], json!({"custom":custom}));
        let model = json!({"id":"model","name":"model","parent":"walker","components":{
            "Transform":{"position":[0,0,0],"scale":[1,1,3]},"MeshRenderer":{"mesh":"wall"}}});
        let baked = mesh(vec![floor(), parent, model], settings());
        assert!(baked.polygon_corners().eq(open.polygon_corners()), "{name}");
    }
}

#[derive(Resource, Default)]
struct Log(Vec<String>);
fn record(world: &mut World, _: Entity, event: &EngineEvent) -> Result<()> {
    world.resource_mut::<Log>().0.push(event.name.clone());
    Ok(())
}
/// Floors on either side of a 1 m gap (x 3..4) and a 2 m ledge at x = 8.
fn gap_and_ledge() -> Vec<Value> {
    vec![
        body("high", [1.5, 1.5, 2.], json!({"half_extents":[1.5,0.5,2]})),
        body("middle", [6., 1.5, 2.], json!({"half_extents":[2,0.5,2]})),
        body("low", [10., -0.5, 2.], json!({"half_extents":[2,0.5,2]})),
    ]
}
/// Runs a move_to agent from `from` to `to`; true when it arrives over a link.
fn walks(dir: &tempfile::TempDir, from: [f32; 3], to: [f32; 3]) -> bool {
    let mut scene: Value =
        serde_json::from_slice(&fs::read(dir.path().join("scene.json")).unwrap()).unwrap();
    let path = dir.path().join("project.json");
    let mut project: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let assets = project["assets"].as_array_mut().unwrap();
    if !assets.iter().any(|asset| asset["id"] == "walk") {
        assets.push(json!({"id":"walk","kind":"graph","path":"walk.graph.json"}));
        fs::write(path, project.to_string()).unwrap();
    }
    let graph = super::navigation_service::move_tree(json!(to));
    fs::write(dir.path().join("walk.graph.json"), graph.to_string()).unwrap();
    let events = ["navigation.arrived", "navigation.link_entered"];
    let bindings: Vec<Value> = events
        .iter()
        .map(|e| json!({"event":e,"handler":"record"}))
        .collect();
    scene["entities"] = json!([entity(
        "agent",
        from,
        json!({"EventBindings":{"bindings":bindings},"custom":{"engine.NavigationAgent":
            {"version":1,"data":{"speed":4}},
            "engine.BehaviorTreeAgent":{"version":1,"data":{"graph":"walk","navmesh":"nav"}}}}),
    )]);
    fs::write(dir.path().join("scene.json"), scene.to_string()).unwrap();
    let mut runtime = Runtime::new(load(dir)).unwrap();
    runtime
        .app_mut()
        .world_mut()
        .insert_resource(Log::default());
    register_event_handler(runtime.app_mut(), "record", record).unwrap();
    runtime.start().unwrap();
    for _ in 0..80 {
        runtime.tick(0.1, InputSnapshot::default()).unwrap();
    }
    let at = world_transform(runtime.app().world(), runtime.entity("agent").unwrap())
        .unwrap()
        .position();
    let log = &runtime.app().world().resource::<Log>().0;
    events.iter().all(|e| log.iter().any(|n| n == e))
        && (at[0] - to[0]).hypot(at[2] - to[2]) < 0.2
        && (at[1] - to[1]).abs() < 0.2
}

#[test]
fn navmesh_generated_links_cross_a_gap_and_a_ledge() {
    let mut linked = settings();
    linked.links = Some(LinkGeneration::default());
    let dir = project(gap_and_ledge());
    let document = navigation_from_scene(&load(&dir), linked, vec![]).unwrap();
    fs::write(
        dir.path().join("navigation.json"),
        serde_json::to_vec(&document).unwrap(),
    )
    .unwrap();
    let mesh = document.bake().unwrap();
    let kinds = |kind| {
        mesh.generated_links()
            .iter()
            .filter(|l| l.kind == kind)
            .count()
    };
    assert!(kinds(LinkKind::Jump) > 0);
    assert!(kinds(LinkKind::Drop) > 0);
    let overlay = NavOverlay::new(&mesh);
    let route = |from, to| {
        mesh.find_route(from, to, QuerySettings::default(), Some(&overlay))
            .unwrap()
    };
    let jump = route([1., 2., 2.], [6., 2., 2.]);
    assert!(matches!(jump.path, NavPath::Reached { .. }));
    assert_eq!(jump.links.len(), 1);
    let drop = route([6., 2., 2.], [11., 0., 2.]);
    assert!(matches!(drop.path, NavPath::Reached { .. }));
    assert_eq!(drop.links.len(), 1);
    // A drop is one way.
    assert_eq!(
        route([11., 0., 2.], [6., 2., 2.]).path,
        NavPath::Unreachable
    );
    assert!(walks(&dir, [1., 2., 2.], [6., 2., 2.]), "jump");
    assert!(walks(&dir, [6., 2., 2.], [11., 0., 2.]), "drop");
}

#[test]
fn navmesh_generated_links_are_absent_when_disabled() {
    let mesh = mesh(gap_and_ledge(), settings());
    assert!(mesh.generated_links().is_empty());
    let overlay = NavOverlay::new(&mesh);
    for (from, to) in [([1., 2., 2.], [6., 2., 2.]), ([6., 2., 2.], [11., 0., 2.])] {
        let route = mesh
            .find_route(from, to, QuerySettings::default(), Some(&overlay))
            .unwrap();
        assert_eq!(route.path, NavPath::Unreachable);
    }
}
