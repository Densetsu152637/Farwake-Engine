//! GPU state of the water features: pipelines, per-body uniforms, meshes and textures, and the
//! per-view copies of scene colour and depth.
mod medium;
mod pipelines;
mod upload;

pub use medium::{camera_underwater, camera_underwater_with_effects};

use crate::WorldRenderError;
use bytemuck::{Pod, Zeroable};
use engine_core::Result;
use engine_project::world::water::{WaterEffectsSet, WaterRenderItem, WaterRenderSet};
use engine_render_pipeline::{
    DEPTH_FORMAT, DrawStats, FeatureContext, FeatureSetup, GpuContext, GpuMesh, HDR_FORMAT,
    RefractionBox,
};
use engine_water::{InteractionFrame, MAX_EXCLUSION_VOLUMES, WaterEffects};
use glam::Mat4;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

const WATER_SHADER: &str = include_str!("water.wgsl");
const UNDERWATER_SHADER: &str = include_str!("underwater.wgsl");
const EFFECTS_SHADER: &str = include_str!("effects.wgsl");
/// Gerstner waves the shader evaluates (the model's maximum).
pub const GPU_WAVES: usize = engine_water::MAX_GERSTNER_WAVES;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct WaterUniform {
    world_from_local: [[f32; 4]; 4],
    params: [f32; 4],
    params2: [f32; 4],
    shallow: [f32; 4],
    deep: [f32; 4],
    absorption: [f32; 4],
    foam: [f32; 4],
    fog: [f32; 4],
    shore: [f32; 4],
    waves_a: [[f32; 4]; GPU_WAVES],
    waves_b: [[f32; 4]; GPU_WAVES],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FogUniform {
    color_density: [f32; 4],
    absorption: [f32; 4],
}

/// `Effects` of effects.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct EffectsUniform {
    local_from_world: [[f32; 4]; 4],
    flags: [f32; 4],
    lod: [f32; 4],
    half_extent: [[f32; 4]; MAX_EXCLUSION_VOLUMES],
    box_from_world: [[[f32; 4]; 4]; MAX_EXCLUSION_VOLUMES],
    field: [f32; 4],
    field_info: [f32; 4],
}

fn dry_boxes(
    local_from_world: Mat4,
    effects: &WaterEffects,
) -> impl Iterator<Item = RefractionBox> + '_ {
    effects
        .exclusions
        .iter()
        .take(MAX_EXCLUSION_VOLUMES)
        .map(move |volume| RefractionBox {
            box_from_world: (volume.box_from_water * local_from_world).to_cols_array_2d(),
            half_extent: volume.half_extent.extend(0.0).to_array(),
        })
}

fn effects_uniform(item: &WaterRenderItem, effects: &WaterEffects) -> EffectsUniform {
    let local_from_world = Mat4::from_cols_array_2d(&item.world_from_local).inverse();
    let mut u = EffectsUniform::zeroed();
    u.local_from_world = local_from_world.to_cols_array_2d();
    for (i, volume) in dry_boxes(local_from_world, effects).enumerate() {
        u.box_from_world[i] = volume.box_from_world;
        u.half_extent[i] = volume.half_extent;
    }
    u.flags = [
        effects.exclusions.len().min(MAX_EXCLUSION_VOLUMES) as f32,
        f32::from(u8::from(effects.reflections)),
        effects.scattering,
        0.0,
    ];
    if let Some(lod) = effects.lod {
        u.lod = [
            lod.near_extent,
            lod.reach,
            lod.snap(item.grid_resolution),
            0.0,
        ];
    }
    if let Some(field) = &effects.interaction {
        let s = field.settings();
        u.field = [
            s.center[0] - s.size[0] * 0.5,
            s.center[1] - s.size[1] * 0.5,
            s.size[0],
            s.size[1],
        ];
        u.field_info = [s.resolution as f32, s.deep_foam_depth, 0.0, 0.0];
    }
    u
}

struct Prepared {
    layout: wgpu::BindGroupLayout,
    fog_layout: wgpu::BindGroupLayout,
    water: wgpu::RenderPipeline,
    separator: wgpu::RenderPipeline,
    glass_separator: wgpu::RenderPipeline,
    uncut_depth: wgpu::RenderPipeline,
    shadow: wgpu::RenderPipeline,
    shadow_indices: wgpu::BindGroup,
    shadow_index_stride: u32,
    _shadow_index_buffer: wgpu::Buffer,
    underwater: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    /// 1 x 1 placeholders for bodies without an ocean frame or shore grid.
    blank_rgba: wgpu::Texture,
    blank_rg: wgpu::Texture,
    blank_color: wgpu::Texture,
    blank_depth: wgpu::Texture,
    fog_uniform: wgpu::Buffer,
    fog_effects: wgpu::Buffer,
}

/// Per-view copies of the HDR colour and depth (render size).
struct SceneCopies {
    size: [u32; 2],
    color: wgpu::Texture,
    depth: wgpu::Texture,
}

struct GpuBody {
    revision: u64,
    uniform: wgpu::Buffer,
    effects: wgpu::Buffer,
    mesh: Arc<GpuMesh>,
    /// Grid side, displacement and normal textures, and the time bits of the uploaded frame.
    ocean: Option<(usize, wgpu::Texture, wgpu::Texture, usize)>,
    /// Shore texture and the FNV-1a hash of the uploaded grid.
    shore: Option<(wgpu::Texture, usize)>,
    /// Interaction grid texture and the field whose samples it holds.
    interaction: Option<(wgpu::Texture, Arc<InteractionFrame>)>,
}

/// Counts of one water pass.
#[derive(Default)]
pub(crate) struct FrameDraw {
    pub bodies: usize,
    pub draw_calls: usize,
    pub uploads: u64,
    pub notes: Vec<String>,
}

#[derive(Default)]
pub(crate) struct Shared {
    prepared: Option<Prepared>,
    bodies: BTreeMap<String, GpuBody>,
    grids: HashMap<u32, Arc<GpuMesh>>,
    copies: Option<SceneCopies>,
}

/// The scene colour and depth a body bind group samples (copies, or placeholders for the
/// shadow pass).
struct SceneViews<'a> {
    color: &'a wgpu::TextureView,
    depth: &'a wgpu::TextureView,
    submerged: &'a wgpu::TextureView,
}

/// The bind group of one body: its uniform, ocean and shore textures (placeholders where it
/// has none), the scene views and the sampler.
fn body_bind_group(
    gpu: &GpuContext,
    prepared: &Prepared,
    body: &GpuBody,
    scene: &SceneViews<'_>,
    label: &str,
) -> wgpu::BindGroup {
    let blank = prepared.blank_rgba.create_view(&Default::default());
    let blank_rg = prepared.blank_rg.create_view(&Default::default());
    let (displacement, normal) = match &body.ocean {
        Some((_, d, n, _)) => (
            d.create_view(&Default::default()),
            n.create_view(&Default::default()),
        ),
        None => (blank.clone(), blank),
    };
    let shore = body
        .shore
        .as_ref()
        .map_or(blank_rg, |(t, _)| t.create_view(&Default::default()));
    let interaction = body.interaction.as_ref().map_or_else(
        || displacement.clone(),
        |(t, _)| t.create_view(&Default::default()),
    );
    let views = [&displacement, &normal, &shore, scene.color, scene.depth];
    let mut entries = vec![wgpu::BindGroupEntry {
        binding: 0,
        resource: body.uniform.as_entire_binding(),
    }];
    for (binding, view) in (1..).zip(views) {
        entries.push(wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::TextureView(view),
        });
    }
    entries.push(wgpu::BindGroupEntry {
        binding: 6,
        resource: wgpu::BindingResource::Sampler(&prepared.sampler),
    });
    entries.push(wgpu::BindGroupEntry {
        binding: 7,
        resource: body.effects.as_entire_binding(),
    });
    entries.push(wgpu::BindGroupEntry {
        binding: 8,
        resource: wgpu::BindingResource::TextureView(&interaction),
    });
    entries.push(wgpu::BindGroupEntry {
        binding: 9,
        resource: wgpu::BindingResource::TextureView(scene.submerged),
    });
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout: &prepared.layout,
        entries: &entries,
    })
}

/// Records one draw of `mesh` with `group` as bind group 1.
fn draw_body(pass: &mut wgpu::RenderPass<'_>, group: &wgpu::BindGroup, mesh: &GpuMesh) {
    pass.set_bind_group(1, group, &[]);
    pass.set_vertex_buffer(0, mesh.vertex.slice(..));
    match &mesh.index {
        Some(index) => {
            pass.set_index_buffer(index.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..mesh.count, 0, 0..1);
        }
        None => pass.draw(0..mesh.count, 0..1),
    }
}

impl Shared {
    pub(crate) fn is_prepared(&self) -> bool {
        self.prepared.is_some()
    }

    pub(crate) fn prepare(&mut self, setup: &FeatureSetup<'_>) -> Result<()> {
        self.prepared = Some(pipelines::prepared(setup)?);
        self.bodies.clear();
        self.grids.clear();
        self.copies = None;
        Ok(())
    }

    fn prepared(&self, feature: &'static str) -> Result<&Prepared, WorldRenderError> {
        self.prepared
            .as_ref()
            .ok_or(WorldRenderError::not_prepared(feature))
    }

    // Surface, shadow and underwater features can each run alone. Prune before
    // any early return, including an empty world or a camera in air.
    fn live_set<'a>(&mut self, ctx: &FeatureContext<'a>) -> Option<&'a WaterRenderSet> {
        let set = ctx.world.and_then(|w| w.get_resource::<WaterRenderSet>());
        self.bodies
            .retain(|id, _| set.is_some_and(|live| live.items.iter().any(|item| item.id == *id)));
        set
    }

    /// Keep successful bodies in marker order. Each marker points to its
    /// range in the compact box table built only when replay is requested.
    fn sync_bodies<'a>(
        &mut self,
        gpu: &GpuContext,
        items: impl Iterator<Item = &'a WaterRenderItem>,
        effects: Option<&WaterEffectsSet>,
        frame: &mut FrameDraw,
    ) -> Vec<&'a WaterRenderItem> {
        let mut drawn = Vec::new();
        let mut first_box = 0;
        for item in items {
            match self.sync_body(gpu, item) {
                Ok(n) => {
                    if let Some(body) = self.bodies.get_mut(&item.id) {
                        let none = WaterEffects::default();
                        let own = effects.and_then(|e| e.bodies.get(&item.id));
                        let own = own.map_or(&none, |e| e.as_ref());
                        let mut uniform = effects_uniform(item, own);
                        uniform.flags[3] = first_box as f32;
                        first_box += own.exclusions.len().min(MAX_EXCLUSION_VOLUMES);
                        gpu.queue
                            .write_buffer(&body.effects, 0, bytemuck::bytes_of(&uniform));
                        frame.uploads += upload::sync_interaction(gpu, body, own);
                    }
                    frame.uploads += n;
                    drawn.push(item);
                }
                Err(error) => frame.notes.push(format!("{}: {error}", item.id)),
            }
        }
        drawn
    }

    /// Copies the current HDR colour and depth into the per-view copies (resized on demand);
    /// returns views of the colour and depth copies.
    fn copy_scene(
        &mut self,
        ctx: &mut FeatureContext<'_>,
    ) -> Result<(wgpu::TextureView, wgpu::TextureView)> {
        let size = ctx.render_size();
        let copies = match &mut self.copies {
            Some(copies) if copies.size == size => copies,
            slot => {
                let make = |label: &str, format: wgpu::TextureFormat| {
                    ctx.gpu.device.create_texture(&wgpu::TextureDescriptor {
                        label: Some(label),
                        size: wgpu::Extent3d {
                            width: size[0],
                            height: size[1],
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING
                            | wgpu::TextureUsages::COPY_DST
                            | if format == DEPTH_FORMAT {
                                wgpu::TextureUsages::RENDER_ATTACHMENT
                            } else {
                                wgpu::TextureUsages::empty()
                            },
                        view_formats: &[],
                    })
                };
                slot.insert(SceneCopies {
                    size,
                    color: make("world.water scene colour", HDR_FORMAT),
                    depth: make("world.water scene depth", DEPTH_FORMAT),
                })
            }
        };
        let hdr = ctx.scene_color()?.texture.clone();
        let depth = ctx.depth()?.texture.clone();
        let extent = wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        };
        for (from, to) in [(&hdr, &copies.color), (&depth, &copies.depth)] {
            ctx.encoder.copy_texture_to_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: from,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyTextureInfo {
                    texture: to,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                extent,
            );
        }
        Ok((
            copies.color.create_view(&Default::default()),
            copies.depth.create_view(&Default::default()),
        ))
    }

    /// Draws every body of the render set into the view (`world.water`).
    pub(crate) fn draw_water(&mut self, ctx: &mut FeatureContext<'_>) -> Result<FrameDraw> {
        self.prepared(crate::names::WATER)?;
        let mut frame = FrameDraw::default();
        let live = self.live_set(ctx);
        let Some(world) = ctx.world else {
            frame
                .notes
                .push("the host supplied no extracted world".into());
            return Ok(frame);
        };
        let Some(set) = live else {
            frame.notes.push(
                "no WaterRenderSet in the extracted world (call engine_world_render::install)"
                    .into(),
            );
            return Ok(frame);
        };
        let effects = world.get_resource::<WaterEffectsSet>();
        let budget = world
            .get_resource::<super::WaterRefractionBudget>()
            .copied()
            .unwrap_or_default();
        let drawn = self.sync_bodies(ctx.gpu, set.items.iter(), effects, &mut frame);
        if drawn.is_empty() {
            return Ok(frame);
        }
        let (color_view, depth_view) = self.copy_scene(ctx)?;
        let prepared = self.prepared(crate::names::WATER)?;
        let blank = prepared.blank_color.create_view(&Default::default());
        let mut scene = SceneViews {
            color: &color_view,
            depth: &depth_view,
            submerged: &blank,
        };
        let gpu = ctx.gpu;
        let view_group = ctx.view_bind_group;
        let exclusions = drawn
            .iter()
            .filter_map(|item| {
                let own = effects?.bodies.get(&item.id)?;
                (!own.exclusions.is_empty()).then_some((item, own))
            })
            .flat_map(|(item, own)| {
                dry_boxes(
                    Mat4::from_cols_array_2d(&item.world_from_local).inverse(),
                    own,
                )
            });
        let submerged =
            ctx.capture_transparency(&depth_view, budget.bytes, exclusions, |pass, glass| {
                pass.set_pipeline(if glass {
                    &prepared.glass_separator
                } else {
                    &prepared.separator
                });
                pass.set_bind_group(0, view_group, &[]);
                for item in &drawn {
                    let body = &self.bodies[&item.id];
                    let group =
                        body_bind_group(gpu, prepared, body, &scene, "world.water separator");
                    draw_body(pass, &group, &body.mesh);
                }
            })?;
        if let Some(layer) = &submerged {
            scene.submerged = layer;
            frame.draw_calls += drawn.len();
        }
        let groups: Vec<_> = drawn
            .iter()
            .map(|item| {
                let body = &self.bodies[&item.id];
                let group = body_bind_group(ctx.gpu, prepared, body, &scene, "world.water");
                (group, body.mesh.clone())
            })
            .collect();
        let mut pass = ctx.scene_pass("world.water")?;
        pass.set_pipeline(&prepared.water);
        pass.set_bind_group(0, view_group, &[]);
        for (group, mesh) in &groups {
            draw_body(&mut pass, group, mesh);
        }
        drop(pass);
        frame.bodies = groups.len();
        frame.draw_calls += groups.len();
        Ok(frame)
    }

    /// Opted-in water draws opaque depth from the same displaced mesh and uniforms as colour.
    pub(crate) fn draw_shadow(
        &mut self,
        ctx: &mut FeatureContext<'_>,
    ) -> Result<(FrameDraw, DrawStats)> {
        self.prepared(crate::names::WATER)?;
        let mut frame = FrameDraw::default();
        let Some(set) = self.live_set(ctx) else {
            return Ok((frame, Default::default()));
        };
        let views = ctx.shadow_views()?.to_vec();
        if views.is_empty() {
            return Ok((frame, Default::default()));
        }
        let casters = set.items.iter().filter(|i| i.cast_shadows);
        let effects = ctx.world.and_then(|w| w.get_resource::<WaterEffectsSet>());
        let drawn = self.sync_bodies(ctx.gpu, casters, effects, &mut frame);
        if drawn.is_empty() {
            return Ok((frame, Default::default()));
        }
        let prepared = self.prepared(crate::names::WATER)?;
        let blank_color = prepared.blank_color.create_view(&Default::default());
        let blank_depth = prepared.blank_depth.create_view(&Default::default());
        let scene = SceneViews {
            color: &blank_color,
            depth: &blank_depth,
            submerged: &blank_color,
        };
        let groups: Vec<_> = drawn
            .iter()
            .map(|item| {
                let body = &self.bodies[&item.id];
                let group = body_bind_group(ctx.gpu, prepared, body, &scene, "world.water.shadow");
                (group, body.mesh.clone())
            })
            .collect();
        let mut stats = DrawStats::default();
        let view_group = ctx.view_bind_group;
        for (tile, view) in views.iter().enumerate() {
            let mut pass = ctx.shadow_pass("world.water.shadow", tile)?;
            pass.set_pipeline(&prepared.shadow);
            pass.set_bind_group(0, view_group, &[]);
            pass.set_bind_group(
                2,
                &prepared.shadow_indices,
                &[view.index * prepared.shadow_index_stride],
            );
            for (bind, mesh) in &groups {
                draw_body(&mut pass, bind, mesh);
                stats.draw_calls += 1;
                stats.instances += 1;
            }
        }
        frame.bodies = groups.len();
        Ok((frame, stats))
    }
}
