//! What a scene extraction builds per mesh.

use engine_project::{
    ActionFrame, Project, Runtime,
    rendering3d::{MeshMaterial, MeshMotion},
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
