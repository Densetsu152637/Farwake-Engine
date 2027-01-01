//! Cooked texture blocks reach the textures a loaded runtime draws with.

use engine_project::content::graphics::{cook, cooked};
use engine_project::{Project, Runtime};
use std::fs;

#[test]
fn a_runtime_load_attaches_the_cooked_blocks_of_a_packaged_texture() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("mesh.cgmesh"),
        "CGMESH 1\nvertex -1 -1 0 0 0\nvertex 1 -1 0 1 0\nvertex 0 1 0 0 1\n",
    )
    .unwrap();
    fs::write(
        root.join("scene.json"),
        r#"{"schema":1,"scene_id":"scene","entities":[
            {"id":"camera","name":"Camera","components":{
                "Transform":{"position":[0,0,4]},"Camera3D":{}}},
            {"id":"mesh","name":"Mesh","components":{"Transform":{"position":[0,0,0]},
                "MeshRenderer":{"mesh":"mesh-asset","texture":"colour"}}}
        ]}"#,
    )
    .unwrap();
    fs::write(
        root.join("project.json"),
        r#"{"schema":1,"name":"blocks","startup_scene":"scene.json","assets":[
            {"id":"mesh-asset","kind":"mesh","path":"mesh.cgmesh"},
            {"id":"colour","kind":"texture","path":"c.png"}
        ]}"#,
    )
    .unwrap();
    image::RgbaImage::from_pixel(32, 16, image::Rgba([40, 80, 120, 255]))
        .save(root.join("c.png"))
        .unwrap();
    let project = Project::load(root.join("project.json")).unwrap();
    cook(&project, "colour").unwrap();

    let runtime = Runtime::new(project).unwrap();
    let frame = runtime.extract_scene_frame().unwrap();
    let texture = frame.meshes[0].texture.as_ref().unwrap();
    assert!(
        cooked(texture).is_some(),
        "the runtime loader did not attach the cooked blocks"
    );
    let blocks = std::sync::Arc::downgrade(&cooked(texture).unwrap());
    drop(runtime);
    assert!(
        blocks.upgrade().is_none(),
        "the lookup retained the mip chain"
    );
    assert!(cooked(texture).is_none());
    assert_eq!(texture.pixels, [40, 80, 120, 255].repeat(32 * 16));
}
