//! What a scene extraction builds per mesh.

use engine_project::{
    Project, Runtime,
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

/// The frame of an unchanged second extraction points at the text, material and options the
/// first one built, so none of them is allocated once per mesh and frame. The workspace forbids
/// the unsafe allocator that would count allocations, so the sharing is what is asserted.
#[test]
fn an_unchanged_extraction_shares_every_mesh_id_material_and_option() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("mesh.cgmesh"),
        "CGMESH 1\nvertex -1 -1 0 0 0\nvertex 1 -1 0 1 0\nvertex 0 1 0 0 1\n",
    )
    .unwrap();
    let mut entities = vec![json!({"id":"camera","name":"Camera","components":{
        "Transform":{"position":[0,0,4]},"Camera3D":{}}})];
    entities.extend((0..3).map(|i| {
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
    let mut runtime = Runtime::new(project).unwrap();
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
    for ((a_id, a), (b_id, b)) in first.mesh_options.iter().zip(&second.mesh_options) {
        assert!(std::ptr::eq(a_id.as_str(), b_id.as_str()), "{a_id}");
        assert!(std::ptr::eq(&**a, &**b), "{a_id}");
    }
    assert_eq!(second.mesh_motion.len(), 1);
    for (a_id, b_id) in first.mesh_motion.keys().zip(second.mesh_motion.keys()) {
        assert!(std::ptr::eq(a_id.as_str(), b_id.as_str()), "{a_id}");
    }
}

#[test]
fn the_architecture_guide_does_not_claim_one_full_extraction_per_presented_frame() {
    // The desktop runner extracts the full frame for the ticks it records, not for each redraw.
    let guide = include_str!("../../../docs/architecture.md");
    assert!(!guide.contains("once per presented frame"));
}
