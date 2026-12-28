//! The reference scenes of the frame work gate (`tests/frame_gate.rs`) and of
//! the frame time report (`engine-desktop` example `prf_frame_gate`), so both
//! measure the same frames. Changing a scene changes the committed baseline of
//! the gate (docs/profiling.md).

use engine_render_pipeline::{
    Activity, Decal, EngineVertex, Error, GpuContext, GpuMesh, GradingSettings, Light, LightList,
    MaterialParams, NoHost, OutputTarget, PostSettings, Result, SceneFrame, SceneMesh,
    ScenePipeline, ShadowSettings, SsrSettings, ViewData, ViewId, ViewReport, Viewport, names,
};
use glam::{Mat4, Vec3};
use std::sync::Arc;

/// Names of the reference scenes, in the order [`reference_scenes`] returns them.
pub const SCENE_NAMES: [&str; 3] = ["instanced", "lit-shadows", "screen-effects"];

// Default presentation copies the retained display to the composite target
// and then copies the composite to the final output, even with no overlays.
const PRESENTATION_COPIES: usize = 2;

/// One fixed scene seen by one fixed camera.
pub struct ReferenceScene {
    pub name: &'static str,
    /// The camera and its effects.
    pub view: ViewData,
    lights: LightList,
    objects: Vec<Object>,
    required_features: &'static [&'static str],
    scene_fullscreen_draws: usize,
}

struct Object {
    id: String,
    mesh: Arc<GpuMesh>,
    position: Vec3,
    unlit: bool,
}

impl ReferenceScene {
    /// Render one frame into `target`, rejecting incomplete workloads in both
    /// the work gate and the timing report.
    pub fn render(
        &self,
        pipeline: &mut ScenePipeline,
        target: &OutputTarget,
    ) -> Result<ViewReport> {
        let report = self.render_variant(pipeline, target)?;
        self.validate_report(&report)?;
        Ok(report)
    }

    /// Check the work of this frame before aggregating any counters.
    pub(super) fn validate_report(&self, report: &ViewReport) -> Result<()> {
        if report.aborted {
            return Err(Error::Invalid(format!("{} frame aborted", self.name)));
        }
        for &name in self.required_features {
            let activity = report.features.get(name).map(|state| &state.activity);
            if activity != Some(&Activity::Ran) {
                return Err(Error::Invalid(format!(
                    "{} requires {name} to run, got {activity:?}",
                    self.name
                )));
            }
        }
        // A neutral post feature can run without issuing its composite.
        // Include the presentation copies so they cannot mask a missing draw.
        let expected = self.scene_fullscreen_draws + PRESENTATION_COPIES;
        if report.fullscreen_draws != expected {
            return Err(Error::Invalid(format!(
                "{} requires {expected} fullscreen draws, got {}",
                self.name, report.fullscreen_draws
            )));
        }
        self.validate_geometry(report)
    }

    fn validate_geometry(&self, report: &ViewReport) -> Result<()> {
        // These scenes use render_view without visibility data. Every caster
        // draws in all four sun cascades on every frame, without atlas reuse.
        let shadow_views = if self.required_features.contains(&names::SHADOWS) {
            const SUN_CASCADES: usize = 4;
            if !report.lighting.shadows_enabled || report.lighting.shadow_views != SUN_CASCADES {
                return Err(Error::Invalid(format!(
                    "{} requires {SUN_CASCADES} active shadow views, got enabled={} and {} views",
                    self.name, report.lighting.shadows_enabled, report.lighting.shadow_views
                )));
            }
            SUN_CASCADES
        } else {
            0
        };
        // Count the required passes independently of the reported work. A
        // shadow draw must never make up for a missing camera batch.
        let camera_passes = [names::OPAQUE, names::NORMALS, names::SURFACE_MATERIAL]
            .into_iter()
            .filter(|name| self.required_features.contains(name))
            .count();
        let meshes = self.objects.len();
        let instances = meshes * (camera_passes + shadow_views);
        if report.draws != meshes || report.draw_calls == 0 || report.instances != instances {
            return Err(Error::Invalid(format!(
                "{} requires {meshes} submitted meshes, geometry draws and {instances} instances, \
                 got {} meshes, {} draws and {} instances",
                self.name, report.draws, report.draw_calls, report.instances
            )));
        }
        Ok(())
    }

    /// Render a control that deliberately omits reference passes.
    pub(super) fn render_variant(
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
        required_features: &[names::OPAQUE, names::OUTPUT],
        scene_fullscreen_draws: 1,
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
        required_features: &[names::SHADOWS, names::OPAQUE, names::OUTPUT],
        scene_fullscreen_draws: 1,
    };

    // Post-processing, screen-space reflections and a decal.
    let mut view = camera(size)?;
    // Neutral defaults only tonemap. Grading also encodes the post composite.
    view.post = Some(PostSettings {
        grading: GradingSettings {
            enabled: true,
            saturation: 0.8,
            ..Default::default()
        },
        ..Default::default()
    });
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
        required_features: &[
            names::SHADOWS,
            names::SSR,
            names::POST,
            names::TONEMAP,
            names::DECALS,
            names::OPAQUE,
            names::NORMALS,
            names::SURFACE_MATERIAL,
        ],
        scene_fullscreen_draws: 4, // Decal, SSR, grading composite and tonemap.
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
