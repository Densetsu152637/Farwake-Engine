use super::*;
use engine_project::content::{Mesh, Vertex};
use std::sync::Arc;

fn slab(mesh: &mut Mesh, y: f32, depth: f32) {
    let offset = mesh.vertices.len() as u32;
    for h in [y - depth, y] {
        for [x, z] in [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]] {
            mesh.vertices.push(Vertex {
                position: [x, h, z],
                color: [1.; 4],
                uv: [x, z],
            });
        }
    }
    mesh.indices
        .extend([4, 7, 6, 4, 6, 5, 0, 1, 2, 0, 2, 3].map(|i| offset + i));
    for i in 0..4 {
        let j = (i + 1) % 4;
        mesh.indices
            .extend([i, i + 4, j + 4, i, j + 4, j].map(|k| offset + k));
    }
}

#[test]
fn bake_isolates_shells_and_distinguishes_flat_seams_from_folds() {
    let mut mesh = Mesh::default();
    slab(&mut mesh, 0., 0.6);
    // A second shell inside the first intersects the centroid ray sooner.
    slab(&mut mesh, -0.1, 0.05);
    let out = bake_subsurface_geometry(&mesh).unwrap();
    assert_eq!(out.indices.len(), mesh.indices.len() * 6);
    assert_eq!(out.uv2.len(), out.vertices.len());
    assert!((out.uv2[6][0] - 0.6).abs() < 1e-6);
    assert!((out.uv2[12 * 7 + 6][0] - 0.05).abs() < 1e-6);
    assert_eq!(out.uv2[5][1], 1.); // midpoint of coplanar diagonal
    assert_eq!(out.uv2[1][1], 0.); // midpoint on right-angle fold
    assert!(mesh.uv2.is_empty());
    mesh.uv2 = vec![[0., 1.]; mesh.vertices.len()];
    assert!(bake_subsurface_geometry(&mesh).is_err());
    mesh.uv2.clear();
    mesh.indices.truncate(mesh.indices.len() - 3);
    assert!(bake_subsurface_geometry(&mesh).is_err());
    mesh.indices.resize(2049 * 3, 0);
    assert!(bake_subsurface_geometry(&mesh).is_err());
}

#[test]
fn authored_geometry_reuses_static_bakes_and_bypasses_disabled_profiles() {
    let dir = fixture();
    let path = dir.path().join("scene.json");
    let mut scene: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    scene["entities"][2]["components"]["MeshMaterial"] =
        json!({"subsurface":{"quality":"geometry","strength":1.,"distance":[0.5,0.5,0.5]}});
    let mut second = scene["entities"][2].clone();
    second["id"] = json!("second");
    scene["entities"].as_array_mut().unwrap().push(second);
    let load = |scene: &serde_json::Value| {
        fs::write(&path, serde_json::to_vec(scene).unwrap()).unwrap();
        Runtime::new(Project::load(dir.path().join("project.json")).unwrap()).unwrap()
    };
    assert!(load(&scene).extract_scene_frame().is_err());
    let mut mesh = Mesh::default();
    slab(&mut mesh, 0., 0.2);
    fs::write(
        dir.path().join("mesh.cgmesh"),
        serde_json::to_vec(&mesh).unwrap(),
    )
    .unwrap();
    let game = load(&scene);
    let frame = game.extract_scene_frame().unwrap();
    assert!(Arc::ptr_eq(&frame.meshes[0].mesh, &frame.meshes[1].mesh));
    assert!((frame.meshes[0].mesh.uv2[6][0] - 0.2).abs() < 1e-6);
    scene["entities"][2]["components"]["MeshMaterial"]["subsurface"]["strength"] = json!(0.);
    let game = load(&scene);
    let frame = game.extract_scene_frame().unwrap();
    assert!(frame.meshes.iter().any(|draw| draw.mesh.uv2.is_empty()));
}

fn geometry_runtime(count: usize) -> (Runtime, tempfile::TempDir) {
    let dir = fixture();
    let mut mesh = Mesh::default();
    slab(&mut mesh, 0., 0.2);
    let mut assets = vec![json!({"id":"next","kind":"scene","path":"next.json"})];
    let camera = json!({"id":"camera","name":"Camera","components":{"Transform":{"position":[0,0,4]},"Camera3D":{}}});
    let mut entities = vec![camera.clone()];
    for index in 0..=count {
        let id = format!("slab-{index}");
        let path = format!("{id}.cgmesh");
        fs::write(dir.path().join(&path), serde_json::to_vec(&mesh).unwrap()).unwrap();
        assets.push(json!({"id":id,"kind":"mesh","path":path}));
        let entity = json!({"id":id,"name":id,"components":{"Transform":{"position":[0,0,0]},"MeshRenderer":{"mesh":id},"MeshMaterial":{"subsurface":{"quality":"geometry"}}}});
        if index < count {
            entities.push(entity);
        } else {
            let next = json!({"schema":1,"scene_id":"next","entities":[camera,entity]});
            fs::write(
                dir.path().join("next.json"),
                serde_json::to_vec(&next).unwrap(),
            )
            .unwrap();
        }
    }
    let scene = json!({"schema":1,"scene_id":"scene","entities":entities});
    fs::write(
        dir.path().join("scene.json"),
        serde_json::to_vec(&scene).unwrap(),
    )
    .unwrap();
    let project = json!({"schema":1,"name":"bakes","startup_scene":"scene.json","assets":assets});
    let path = dir.path().join("project.json");
    fs::write(&path, serde_json::to_vec(&project).unwrap()).unwrap();
    (Runtime::new(Project::load(path).unwrap()).unwrap(), dir)
}

#[test]
fn scene_switch_reclaims_unreferenced_bakes_before_applying_the_limit() {
    let (mut game, _dir) = geometry_runtime(128);
    game.start().unwrap();
    let frame = game.extract_scene_frame().unwrap();
    assert_eq!(frame.meshes.len(), 128);
    drop(frame);
    game.request_scene("next", "", "").unwrap();
    game.tick(1. / 60., Default::default()).unwrap();
    let next = game.extract_scene_frame().unwrap();
    assert_eq!(next.meshes.len(), 1);
    assert_eq!(next.meshes[0].id, "slab-128");
}

#[test]
fn inserting_motion_invalidates_a_retained_geometry_draw() {
    let (mut game, _dir) = geometry_runtime(1);
    assert_eq!(game.extract_scene_frame().unwrap().meshes.len(), 1);
    let id = game.entity("slab-0").unwrap();
    game.app_mut()
        .world_mut()
        .entity_mut(id)
        .insert(MeshMotion::default());
    let retained = game
        .extract_scene_frame()
        .expect_err("retained bake accepted motion");
    let scratch = game
        .extract_scene_frame_from_scratch()
        .expect_err("scratch bake accepted motion");
    assert_eq!(retained.diagnostics[0].code, "material.subsurface.geometry");
    assert_eq!(retained.diagnostics[0].code, scratch.diagnostics[0].code);
    game.app_mut()
        .world_mut()
        .entity_mut(id)
        .remove::<MeshMotion>();
    assert_eq!(game.extract_scene_frame().unwrap().meshes.len(), 1);
}

fn baked(id: &str) -> engine_project::MeshRenderer {
    serde_json::from_value(json!({"mesh":id})).unwrap()
}

fn spawn_baked(game: &mut Runtime, mesh: &str) -> bevy_ecs::entity::Entity {
    let material: MeshMaterial =
        serde_json::from_value(json!({"subsurface":{"quality":"geometry"}})).unwrap();
    game.app_mut()
        .world_mut()
        .spawn((engine_project::Transform::default(), baked(mesh), material))
        .id()
}

fn assert_matches_scratch(game: &Runtime, count: usize) {
    let retained = game.extract_scene_frame().unwrap();
    assert_eq!(retained.meshes.len(), count);
    let scratch = game.extract_scene_frame_from_scratch().unwrap();
    let drawn = |frame: &engine_project::rendering3d::SceneRenderFrame| {
        let mut draws: Vec<_> = frame
            .meshes
            .iter()
            .map(|draw| (draw.id.clone(), draw.model, draw.mesh.uv2.clone()))
            .collect();
        draws.sort_by(|a, b| a.0.cmp(&b.0));
        draws
    };
    assert_eq!(drawn(&retained), drawn(&scratch));
    assert!(Arc::ptr_eq(
        &retained.meshes[0].mesh,
        &scratch.meshes[0].mesh
    ));
}

#[test]
fn scene_switch_reclaims_bakes_a_held_frame_still_uses() {
    let (mut game, _dir) = geometry_runtime(128);
    game.start().unwrap();
    let held = game.extract_scene_frame().unwrap();
    game.request_scene("next", "", "").unwrap();
    game.tick(1. / 60., Default::default()).unwrap();
    assert_matches_scratch(&game, 1);
    assert_eq!(held.meshes.len(), 128);
}

#[test]
fn despawned_bakes_do_not_count_against_a_new_one() {
    let (mut game, _dir) = geometry_runtime(128);
    let held = game.extract_scene_frame().unwrap();
    for index in 0..128 {
        let id = game.entity(&format!("slab-{index}")).unwrap();
        game.app_mut().world_mut().despawn(id);
    }
    spawn_baked(&mut game, "slab-128");
    assert_matches_scratch(&game, 1);
    assert_eq!(held.meshes.len(), 128);
}

#[test]
fn changing_one_mesh_at_the_bake_limit_replaces_its_bake() {
    let (mut game, _dir) = geometry_runtime(128);
    let held = game.extract_scene_frame().unwrap();
    let id = game.entity("slab-0").unwrap();
    game.app_mut()
        .world_mut()
        .entity_mut(id)
        .insert(baked("slab-128"));
    assert_matches_scratch(&game, 128);
    assert_eq!(held.meshes.len(), 128);
}

#[test]
fn extraction_recovers_after_exceeding_the_bake_limit() {
    let (mut game, _dir) = geometry_runtime(128);
    let held = game.extract_scene_frame().unwrap();
    let extra = spawn_baked(&mut game, "slab-128");
    for result in [
        game.extract_scene_frame(),
        game.extract_scene_frame(),
        game.extract_scene_frame_from_scratch(),
    ] {
        let error = result.expect_err("129 distinct bakes exceed the limit");
        assert_eq!(error.diagnostics[0].code, "material.subsurface.geometry");
    }
    let id = game.entity("slab-0").unwrap();
    game.app_mut().world_mut().despawn(id);
    assert_matches_scratch(&game, 128);
    game.app_mut().world_mut().despawn(extra);
    assert_matches_scratch(&game, 127);
    assert_eq!(held.meshes.len(), 128);
}
