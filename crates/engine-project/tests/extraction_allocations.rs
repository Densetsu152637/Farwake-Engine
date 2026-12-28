//! What a scene extraction builds per mesh.

use engine_project::{
    ActionFrame, AuthoredId, MeshRenderer, Project, Runtime, Transform,
    rendering3d::{HiZOccluder, MeshMaterial, MeshMotion, MotionTopology},
};
use serde_json::json;
use std::fs;

#[test]
fn meshes_of_the_3d_pass_skip_the_2d_material_lookup() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("mesh.cgmesh"),
        "CGMESH 1\nvertex -1 -1 0 0 0\nvertex 1 -1 0 1 0\nvertex 0 1 0 0 1\n",
    )
    .unwrap();
    let scene = json!({"schema":1,"scene_id":"scene","entities":[
        {"id":"camera","name":"Camera","components":{
            "Transform":{"position":[0,0,4]},"Camera3D":{}}},
        {"id":"mesh","name":"Mesh","components":{
            "Transform":{"position":[0,0,0]},"MeshRenderer":{"mesh":"mesh-asset"},"MeshMaterial":{}}}
    ]});
    fs::write(
        dir.path().join("scene.json"),
        serde_json::to_vec(&scene).unwrap(),
    )
    .unwrap();
    let project = json!({"schema":1,"name":"lookup-test","startup_scene":"scene.json","assets":[
        {"id":"mesh-asset","kind":"mesh","path":"mesh.cgmesh"}
    ]});
    fs::write(
        dir.path().join("project.json"),
        serde_json::to_vec(&project).unwrap(),
    )
    .unwrap();
    let project = Project::load(dir.path().join("project.json")).unwrap();
    let mut runtime = Runtime::new(project).unwrap();

    let frame = runtime.extract_scene_frame().unwrap();
    assert_eq!(frame.meshes.len(), 1);
    assert!(frame.materials2d.is_empty());

    // A shader that cannot be resolved shows whether the 2D layer looks the material up:
    // its sprites do not, while the 3D record still reports it.
    let mesh = runtime.entity("mesh").unwrap();
    runtime
        .app_mut()
        .world_mut()
        .get_mut::<MeshMaterial>(mesh)
        .unwrap()
        .shader = Some("missing".into());
    assert!(runtime.extract_scene_sprites().unwrap().draws.is_empty());
    let error = runtime.extract_scene_frame().unwrap_err();
    assert_eq!(error.diagnostics[0].code, "render.shader.unknown");
}

fn mesh_scene(count: usize) -> (Runtime, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("mesh.cgmesh"),
        "CGMESH 1\nvertex -1 -1 0 0 0\nvertex 1 -1 0 1 0\nvertex 0 1 0 0 1\n",
    )
    .unwrap();
    let mut entities = vec![json!({"id":"camera","name":"Camera","components":{
        "Transform":{"position":[0,0,4]},"Camera3D":{}}})];
    entities.extend((0..count).map(|i| {
        let id = format!("mesh-{i}");
        json!({"id":id,"name":id,"components":{
            "Transform":{"position":[0,0,0]},"MeshRenderer":{"mesh":"mesh-asset"},
            "MeshMaterial":{},"HiZOccluder":{}}})
    }));
    fs::write(
        dir.path().join("scene.json"),
        serde_json::to_vec(&json!({"schema":1,"scene_id":"scene","entities":entities})).unwrap(),
    )
    .unwrap();
    let project = json!({"schema":1,"name":"sharing-test","startup_scene":"scene.json","assets":[
        {"id":"mesh-asset","kind":"mesh","path":"mesh.cgmesh"}
    ]});
    fs::write(
        dir.path().join("project.json"),
        serde_json::to_vec(&project).unwrap(),
    )
    .unwrap();
    let project = Project::load(dir.path().join("project.json")).unwrap();
    (Runtime::new(project).unwrap(), dir)
}

#[test]
fn an_unchanged_extraction_shares_every_mesh_id_material_and_option() {
    let (mut runtime, _dir) = mesh_scene(3);
    let mesh = runtime.entity("mesh-0").unwrap();
    runtime
        .app_mut()
        .world_mut()
        .entity_mut(mesh)
        .insert(MeshMotion::default());

    let first = runtime.extract_scene_frame().unwrap();
    let second = runtime.extract_scene_frame().unwrap();
    assert_eq!(second.meshes.len(), 3);
    for (a, b) in first.meshes.iter().zip(&second.meshes) {
        assert!(std::ptr::eq(a.id.as_str(), b.id.as_str()), "{}", a.id);
        assert!(std::ptr::eq(&*a.material, &*b.material), "{}", a.id);
    }
    assert_eq!(second.mesh_options.len(), 3);
    for ((a_id, a), (b_id, b)) in first.mesh_options.iter().zip(second.mesh_options.iter()) {
        assert!(std::ptr::eq(a_id.as_str(), b_id.as_str()), "{a_id}");
        assert!(std::ptr::eq(&**a, &**b), "{a_id}");
    }
    assert_eq!(second.mesh_motion.len(), 1);
    for (a_id, b_id) in first.mesh_motion.keys().zip(second.mesh_motion.keys()) {
        assert!(std::ptr::eq(a_id.as_str(), b_id.as_str()), "{a_id}");
    }
}

fn visible_mesh_scene(count: usize) -> (Runtime, tempfile::TempDir) {
    let (mut runtime, dir) = mesh_scene(0);
    let world = runtime.app_mut().world_mut();
    for index in 0..count {
        world.spawn((
            AuthoredId {
                id: format!("mesh-{index}"),
                name: "mesh".into(),
            },
            Transform::default(),
            MeshRenderer {
                version: 1,
                mesh: "mesh-asset".into(),
                texture: None,
            },
            MeshMaterial::default(),
            HiZOccluder::default(),
            MeshMotion::default(),
        ));
    }
    (runtime, dir)
}

fn unchanged_allocations(count: usize) -> [u64; 5] {
    let (runtime, _dir) = visible_mesh_scene(count);
    let warm = runtime.extract_scene_frame().unwrap();
    assert_eq!(warm.meshes.len(), count);
    std::array::from_fn(|_| {
        let allocations = allocation_counter::measure(|| {
            let frame = runtime.extract_scene_frame().unwrap();
            assert_eq!(frame.meshes.len(), count);
            assert_eq!(frame.mesh_motion.len(), count);
            assert_eq!(frame.mesh_options.len(), count);
        });
        let stats = runtime.extraction_stats();
        assert_eq!((stats.drawn, stats.changed, stats.copied), (count, 0, 0));
        allocations.count_total
    })
}

#[test]
fn unchanged_visible_meshes_have_no_per_mesh_allocations() {
    let small = unchanged_allocations(32);
    let large = unchanged_allocations(10_000);
    eprintln!("unchanged extraction allocations for 32 meshes {small:?}, 10,000 meshes {large:?}");
    assert!(
        small.iter().all(|&count| count > 0),
        "allocator is inactive"
    );
    // A frame may grow its contiguous draw buffer geometrically. Even a single
    // temporary string per draw or fresh tree nodes exceed this fixed margin.
    let limit = small.into_iter().min().unwrap() + 32;
    assert!(large.into_iter().all(|count| count <= limit));
}

#[test]
fn a_moving_camera_reuses_visible_maps_while_a_previous_frame_is_held() {
    let count = 10_000;
    let (mut runtime, _dir) = visible_mesh_scene(count);
    let camera = runtime.entity("camera").unwrap();
    let held = runtime.extract_scene_frame().unwrap();
    let allocations = [0.0, 0.1, -0.2, 0.25, -0.125].map(|x| {
        let world = runtime.app_mut().world_mut();
        world.get_mut::<Transform>(camera).unwrap().position[0] = x;
        let sample = allocation_counter::measure(|| {
            let frame = runtime.extract_scene_frame().unwrap();
            assert_eq!(frame.meshes.len(), count);
            assert!(std::ptr::eq(&*held.mesh_options, &*frame.mesh_options));
            assert!(std::ptr::eq(&*held.mesh_motion, &*frame.mesh_motion));
        });
        assert_eq!(runtime.extraction_stats().changed, 0);
        sample.count_total
    });
    eprintln!("moving camera allocations with a held 10,000-mesh frame {allocations:?}");
    assert!(
        allocations
            .iter()
            .all(|&count| count <= allocations[0] + 32)
    );
}

#[test]
fn culling_and_motion_edits_do_not_mutate_previous_snapshots() {
    let (mut runtime, _dir) = mesh_scene(1);
    let camera = runtime.entity("camera").unwrap();
    let mesh = runtime.entity("mesh-0").unwrap();
    let world = runtime.app_mut().world_mut();
    world.entity_mut(mesh).insert(MeshMotion::default());
    let held = runtime.extract_scene_frame().unwrap();
    let mut edited = held.clone();
    edited.mesh_options.clear();
    edited
        .mesh_motion
        .get_mut("mesh-0")
        .unwrap()
        .motion
        .revision = 8;
    let unchanged = runtime.extract_scene_frame().unwrap();
    assert!(unchanged.mesh_options.contains_key("mesh-0"));
    assert_eq!(unchanged.mesh_motion["mesh-0"].motion.revision, 0);

    let world = runtime.app_mut().world_mut();
    world.get_mut::<MeshMotion>(mesh).unwrap().revision = 2;
    let revised = runtime.extract_scene_frame().unwrap();
    assert_eq!(revised.mesh_motion["mesh-0"].motion.revision, 2);
    assert_eq!(runtime.extraction_stats().changed, 0);
    let world = runtime.app_mut().world_mut();
    world.get_mut::<MeshMotion>(mesh).unwrap().displaced = Some(held.meshes[0].mesh.clone());
    let displaced = runtime.extract_scene_frame().unwrap();
    assert!(displaced.mesh_motion["mesh-0"].motion.displaced.is_some());
    let world = runtime.app_mut().world_mut();
    world.entity_mut(mesh).insert(MotionTopology::default());
    let rebound = runtime.extract_scene_frame().unwrap();
    assert_ne!(
        rebound.mesh_motion["mesh-0"].owner,
        held.mesh_motion["mesh-0"].owner
    );

    let world = runtime.app_mut().world_mut();
    world.get_mut::<Transform>(camera).unwrap().position[0] = 1000.0;
    let culled = runtime.extract_scene_frame().unwrap();
    assert!(culled.meshes.is_empty());
    assert!(culled.mesh_motion.is_empty() && culled.mesh_options.is_empty());
    let world = runtime.app_mut().world_mut();
    world.get_mut::<Transform>(camera).unwrap().position[0] = 0.0;
    let returned = runtime.extract_scene_frame().unwrap();
    assert!(returned.mesh_options.contains_key("mesh-0"));
    assert_eq!(returned.mesh_motion["mesh-0"].motion.revision, 2);
    assert!(held.mesh_options.contains_key("mesh-0"));
    assert_eq!(held.mesh_motion["mesh-0"].motion.revision, 0);
    assert!(held.mesh_motion["mesh-0"].motion.displaced.is_none());
}

#[test]
fn unchanged_meshes_share_their_draw_id_and_material_between_frames() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("mesh.cgmesh"),
        "CGMESH 1\nvertex -1 -1 0 0 0\nvertex 1 -1 0 1 0\nvertex 0 1 0 0 1\n",
    )
    .unwrap();
    let scene = json!({"schema":1,"scene_id":"scene","entities":[
        {"id":"camera","name":"Camera","components":{
            "Transform":{"position":[0,0,4]},"Camera3D":{}}},
        {"id":"mesh","name":"Mesh","components":{
            "Transform":{"position":[0,0,0]},"MeshRenderer":{"mesh":"mesh-asset"},
            "MeshMaterial":{},"HiZOccluder":{}}}
    ]});
    fs::write(
        dir.path().join("scene.json"),
        serde_json::to_vec(&scene).unwrap(),
    )
    .unwrap();
    let project = json!({"schema":1,"name":"sharing-test","startup_scene":"scene.json","assets":[
        {"id":"mesh-asset","kind":"mesh","path":"mesh.cgmesh"}
    ]});
    fs::write(
        dir.path().join("project.json"),
        serde_json::to_vec(&project).unwrap(),
    )
    .unwrap();
    let project = Project::load(dir.path().join("project.json")).unwrap();
    let mut runtime = Runtime::new(project).unwrap();
    let mesh = runtime.entity("mesh").unwrap();
    runtime
        .app_mut()
        .world_mut()
        .entity_mut(mesh)
        .insert(MeshMotion::default());
    runtime.start().unwrap();
    for _ in 0..3 {
        runtime.tick(1.0 / 60.0, ActionFrame::default()).unwrap();
    }

    let first = runtime.extract_scene_frame().unwrap();
    let mut second = runtime.extract_scene_frame().unwrap();
    let (a, b) = (&first.meshes[0], &second.meshes[0]);
    assert!(
        std::ptr::eq(a.id.as_ptr(), b.id.as_ptr()),
        "the draw ID is shared, not copied"
    );
    assert!(
        std::ptr::eq(&*a.material, &*b.material),
        "the material is shared, not copied"
    );
    let (options, _) = second.mesh_options.get_key_value("mesh").unwrap();
    let (motion, _) = second.mesh_motion.get_key_value("mesh").unwrap();
    assert!(std::ptr::eq(options.as_ptr(), b.id.as_ptr()));
    assert!(std::ptr::eq(motion.as_ptr(), b.id.as_ptr()));

    // A consumer that edits its frame gets its own material; the record keeps its value.
    let roughness = first.meshes[0].material.roughness;
    second.meshes[0].material.roughness = roughness * 0.5 + 0.125;
    assert_ne!(second.meshes[0].material.roughness, roughness);
    assert_eq!(first.meshes[0].material.roughness, roughness);
    let third = runtime.extract_scene_frame().unwrap();
    assert_eq!(third.meshes[0].material.roughness, roughness);
}

#[test]
fn the_architecture_guide_does_not_claim_one_full_extraction_per_presented_frame() {
    // The desktop runner extracts the full frame for the ticks it records, not for each redraw.
    let guide = include_str!("../../../docs/architecture.md");
    assert!(!guide.contains("once per presented frame"));
}
