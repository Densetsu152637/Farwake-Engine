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
