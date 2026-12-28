//! The reference scenes of the frame work gate (`tests/frame_gate.rs`) and of
//! the frame time report (`engine-desktop` example `prf_frame_gate`), so both
//! measure the same frames. Changing a scene changes the committed baseline of
//! the gate (docs/profiling.md).

use engine_render_pipeline::{
    Decal, EngineVertex, GpuContext, GpuMesh, Light, LightList, MaterialParams, NoHost,
    OutputTarget, PostSettings, Result, SceneFrame, SceneMesh, ScenePipeline, ShadowSettings,
    SsrSettings, ViewData, ViewId, ViewReport, Viewport,
};
use glam::{Mat4, Vec3};
use std::sync::Arc;

/// Names of the reference scenes, in the order [`reference_scenes`] returns them.
pub const SCENE_NAMES: [&str; 3] = ["instanced", "lit-shadows", "screen-effects"];

/// One fixed scene seen by one fixed camera.
pub struct ReferenceScene {
    pub name: &'static str,
    /// The camera and its effects.
    pub view: ViewData,
    lights: LightList,
    objects: Vec<Object>,
}

struct Object {
    id: String,
    mesh: Arc<GpuMesh>,
    position: Vec3,
    unlit: bool,
}

impl ReferenceScene {
    /// Render one frame of the scene into `target`.
    pub fn render(
        &self,
        pipeline: &mut ScenePipeline,
        target: &OutputTarget,
    ) -> Result<ViewReport> {
        let meshes: Vec<SceneMesh<'_>> = self.objects.iter().map(Object::scene_mesh).collect();
        let frame = SceneFrame {
            view: &self.view,
            meshes: &meshes,
            lights: &self.lights,
            world: None,
        };
        pipeline.render_view(&frame, target, &mut NoHost)
    }
}

impl Object {
    fn scene_mesh(&self) -> SceneMesh<'_> {
        SceneMesh {
            id: &self.id,
            mesh: self.mesh.clone(),
            world_from_local: Mat4::from_translation(self.position),
            shader: None,
            params: MaterialParams {
                unlit: self.unlit,
                ..Default::default()
            },
            base_color: None,
            metallic_roughness: None,
            normal_map: None,
            emissive_map: None,
            occlusion_map: None,
            lightmap: None,
        }
    }
}

/// An offscreen output of `size` pixels.
pub fn target(gpu: &GpuContext, size: [u32; 2]) -> OutputTarget {
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("reference scene target"),
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    OutputTarget {
        view: texture.create_view(&Default::default()),
        format,
        size,
        viewport: Viewport::full(size),
    }
}

/// The reference scenes for an output of `size` pixels.
pub fn reference_scenes(gpu: &GpuContext, size: [u32; 2]) -> Result<Vec<ReferenceScene>> {
    let meshes = [1, 2, 4, 8]
        .into_iter()
        .map(|cells| grid(gpu, 0.1, cells))
        .collect::<Result<Vec<_>>>()?;

    // 1024 copies of one unlit mesh: instancing and per-instance bookkeeping.
    let instanced = ReferenceScene {
        name: SCENE_NAMES[0],
        view: camera(size)?,
        lights: LightList::default(),
        objects: objects(1024, &meshes[..1], true),
    };

    // 256 lit meshes of four kinds under a shadowed sun and eight point lights.
    let mut lights = LightList {
        lights: vec![sun()],
    };
    lights.lights.extend((0..8).map(|i| {
        let x = i as f32 - 3.5;
        Light::point(Vec3::new(x, 0.0, -8.0), Vec3::ONE, 20.0, 5.0)
    }));
    let lit = ReferenceScene {
        name: SCENE_NAMES[1],
        view: camera(size)?,
        lights,
        objects: objects(256, &meshes, false),
    };

    // Post-processing, screen-space reflections and a decal.
    let mut view = camera(size)?;
    view.post = Some(PostSettings::default());
    view.ssr = Some(SsrSettings::default());
    view.decals = vec![Decal {
        center: Vec3::new(0.0, 0.0, -10.0),
        ..Default::default()
    }];
    let effects = ReferenceScene {
        name: SCENE_NAMES[2],
        view,
        lights: LightList {
            lights: vec![sun()],
        },
        objects: objects(16, &meshes, false),
    };

    Ok(vec![instanced, lit, effects])
}

fn sun() -> Light {
    Light::directional(Vec3::new(0.3, -1.0, -0.4), Vec3::ONE, 3.0)
        .with_shadow(ShadowSettings::default())
}

fn camera(size: [u32; 2]) -> Result<ViewData> {
    let projection = glam::camera::rh::proj::directx::perspective(
        std::f32::consts::FRAC_PI_3,
        size[0] as f32 / size[1] as f32,
        0.1,
        100.0,
    );
    ViewData::new(ViewId::MAIN, Mat4::IDENTITY, projection, size, size)
}

/// `count` objects on a square ten units ahead of the camera.
fn objects(count: usize, meshes: &[Arc<GpuMesh>], unlit: bool) -> Vec<Object> {
    let side = (count as f32).sqrt().ceil() as usize;
    let at = |n: usize| 8.0 * ((n as f32 + 0.5) / side as f32 - 0.5);
    (0..count)
        .map(|i| Object {
            id: format!("level/props/entity_{i:06}/mesh"),
            mesh: meshes[i % meshes.len()].clone(),
            position: Vec3::new(at(i % side), at(i / side), -10.0),
            unlit,
        })
        .collect()
}

/// A square in the XY plane facing +Z, split into `cells` by `cells` quads.
fn grid(gpu: &GpuContext, half: f32, cells: u32) -> Result<Arc<GpuMesh>> {
    let edge = cells + 1;
    let at = |i: u32| half * (2.0 * i as f32 / cells as f32 - 1.0);
    let vertices: Vec<EngineVertex> = (0..edge * edge)
        .map(|i| EngineVertex {
            position: [at(i % edge), at(i / edge), 0.0],
            uv: [0.0; 2],
            color: [1.0; 4],
            normal: [0.0, 0.0, 1.0],
        })
        .collect();
    let indices: Vec<u32> = (0..cells * cells)
        .flat_map(|i| {
            let low = (i / cells) * edge + i % cells;
            let high = low + edge;
            [low, low + 1, high + 1, low, high + 1, high]
        })
        .collect();
    GpuMesh::from_engine_vertices(&gpu.device, "reference scene grid", &vertices, &indices)
}
