//! The built-in mesh path: material programs, instanced opaque/transparent
//! draws, the shadow, motion and normal passes of engine meshes.

mod cutout;
mod draw;
pub(crate) mod glass;
mod history;
mod pipelines;
mod prepare;
mod upload;

use crate::error::{Context, Result, ensure};
use crate::indirect::{IndirectScene, LightmapBinding};
use crate::resources::{GpuMaterialMap, GpuMesh, GpuTexture};
use crate::source_cache::SourceCache;
use crate::visibility::{IndirectOutput, MeshVisibility, VisibilityBatch};
use engine_render_hiz::VisibilityQuery;
use glam::Mat4;
use history::ModelHistory;
use std::collections::HashMap;
use std::sync::Arc;

/// Most meshes one view draws per frame.
pub const MAX_SCENE_MESHES: usize = 1 << 20;

/// Quadrature budget for direct diffuse scattering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubsurfaceQuality {
    /// Four off-center samples per light.
    Low,
    /// Twelve off-center samples per light.
    High,
    /// Four taps constrained by a baked closed mesh and measured thickness.
    Geometry,
}

/// Scattering profile of a built-in lit mesh. All scalar values are in 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Subsurface {
    /// RGB diffusion lengths in metres.
    pub distance: [f32; 3],
    /// Fraction of diffuse light redistributed.
    pub strength: f32,
    /// RGB fraction of scattered light retained.
    pub tint: [f32; 3],
    /// Slab thickness in metres for transmission, if enabled.
    pub thickness: Option<f32>,
    /// Modulate slab thickness by metallic-roughness red.
    pub thickness_from_red: bool,
    /// Sample count per light.
    pub quality: SubsurfaceQuality,
}

/// Cost of transmitting the opaque scene.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GlassQuality {
    /// Ordinary alpha blending, no scene copy.
    Blend,
    /// Refract an opaque colour and depth snapshot when supported.
    #[default]
    Refract,
}

/// Built-in lit transparent mesh. Distances are in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glass {
    /// Transmitted fraction in 0..=1. Zero bypasses glass.
    pub transmission: f32,
    /// Index of refraction in 1..=3.
    pub ior: f32,
    /// Slab thickness in 0..=10000 metres.
    pub thickness: f32,
    /// Linear RGB absorption coefficients per metre in 0..=10000.
    pub absorption: [f32; 3],
    /// Refraction or ordinary blending.
    pub quality: GlassQuality,
}

impl Default for Glass {
    fn default() -> Self {
        Self {
            transmission: 0.0,
            ior: 1.5,
            thickness: 0.1,
            absorption: [0.0; 3],
            quality: GlassQuality::Refract,
        }
    }
}

impl Glass {
    fn valid(self) -> bool {
        (0.0..=1.0).contains(&self.transmission)
            && (1.0..=3.0).contains(&self.ior)
            && self
                .absorption
                .into_iter()
                .chain([self.thickness])
                .all(|v| (0.0..=10000.0).contains(&v))
    }
}

/// Optional direct-light surface layers, all channels in 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialLayers {
    /// Strength of the dielectric top layer.
    pub clear_coat: f32,
    /// Perceptual roughness of the coat, independent of the base.
    pub coat_roughness: f32,
    /// Strength of the grazing fabric lobe beneath the coat.
    pub sheen: f32,
    /// Linear fabric colour.
    pub sheen_tint: [f32; 3],
}

impl Default for MaterialLayers {
    fn default() -> Self {
        Self {
            clear_coat: 0.0,
            coat_roughness: 0.2,
            sheen: 0.0,
            sheen_tint: [1.0; 3],
        }
    }
}

impl MaterialLayers {
    fn valid(self) -> bool {
        self.sheen_tint
            .into_iter()
            .chain([self.clear_coat, self.coat_roughness, self.sheen])
            .all(|v| (0.0..=1.0).contains(&v))
    }
}

/// Ten vec4s in mesh EngineMaterial. Sprites have a separate layout.
pub(crate) const MATERIAL_BYTES: u64 = 160;

/// Material values of the built-in contract (`EngineMaterial` + `maps`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialParams {
    /// Base colour multiplier, RGBA.
    pub tint: [f32; 4],
    /// Linear emission factor, independent of base tint.
    pub emissive: [f32; 3],
    /// Indirect occlusion strength in 0..=1.
    pub occlusion_strength: f32,
    /// Skip lighting.
    pub unlit: bool,
    /// Metalness, `0..=1`.
    pub metallic: f32,
    /// Perceptual roughness, `0..=1`.
    pub roughness: f32,
    /// Optional glass slab for transparent lit meshes.
    pub glass: Option<Glass>,
    /// Dielectric coat and fabric sheen for built-in lit meshes.
    pub layers: Option<MaterialLayers>,
    /// Built-in mesh diffuse scattering. Disabled by default.
    pub subsurface: Option<Subsurface>,
    /// Strength of the normal map.
    pub normal_scale: f32,
    /// Whether shadows darken the surface.
    pub receive_shadows: bool,
    /// Whether the mesh is drawn into shadow maps.
    pub cast_shadows: bool,
    /// Draw blended, back to front.
    pub transparent: bool,
    /// Keep samples at or above this combined alpha threshold (built-in opaque 3D only).
    pub alpha_cutoff: Option<f32>,
}

impl Default for MaterialParams {
    fn default() -> Self {
        Self {
            tint: [1.0; 4],
            emissive: [0.0; 3],
            occlusion_strength: 1.0,
            unlit: false,
            metallic: 0.0,
            roughness: 0.5,
            glass: None,
            layers: None,
            subsurface: None,
            normal_scale: 1.0,
            receive_shadows: true,
            cast_shadows: true,
            transparent: false,
            alpha_cutoff: None,
        }
    }
}

/// One mesh draw of the built-in path.
#[derive(Clone, Debug)]
pub struct SceneMesh<'a> {
    /// Stable unique id: orders draws and keys motion history.
    pub id: &'a str,
    /// The geometry.
    pub mesh: Arc<GpuMesh>,
    /// Model transform.
    pub world_from_local: Mat4,
    /// Custom material WGSL (the engine material contract); `None` selects
    /// [`LIT_WGSL`](crate::shader::LIT_WGSL).
    pub shader: Option<&'a str>,
    /// Built-in material values.
    pub params: MaterialParams,
    /// Base colour texture.
    pub base_color: Option<Arc<GpuTexture>>,
    /// Metallic-roughness texture.
    pub metallic_roughness: Option<Arc<GpuTexture>>,
    /// Tangent-space normal map. The built-in shader reconstructs positive Z
    /// for BC5 RG textures and reads all three components for RGB textures.
    pub normal_map: Option<Arc<GpuTexture>>,
    /// Optional sRGB emission asset.
    pub emissive_map: Option<Arc<GpuMaterialMap>>,
    /// Optional linear occlusion asset (red).
    pub occlusion_map: Option<Arc<GpuMaterialMap>>,
    /// Supplied lightmap region sampled by the built-in lit shader. Requires an
    /// indirect scene on the view holding that lightmap, `shader: None` and a
    /// mesh with a second UV set. `None` leaves the draw exactly as before.
    pub lightmap: Option<LightmapBinding>,
}

impl SceneMesh<'_> {
    fn geometry_diffusion(&self) -> bool {
        self.params
            .subsurface
            .is_some_and(|s| s.quality == SubsurfaceQuality::Geometry && s.strength > 0.0)
    }
}

pub(crate) struct MeshPreparation<'a, 'm> {
    pub meshes: &'a [SceneMesh<'m>],
    pub camera: glam::Vec3,
    pub reset_history: bool,
    pub indirect: Option<&'a IndirectScene>,
    pub ambient: glam::Vec3,
    pub visibility: Option<&'a [MeshVisibility]>,
    /// Build queries, occluders and indirect batches (`engine.hiz.visibility`
    /// is enabled); otherwise the metadata only selects shadow geometry.
    pub cull: bool,
    /// Allocate the per-view snapshot only when the transparent pass will run.
    pub transparent: bool,
    pub clip_from_world: Mat4,
    pub render_size: [u32; 2],
    /// Build the surface-material pipelines of the built-in lit programs
    /// (`engine.ssr` runs in this view).
    pub surface: bool,
    /// Material guides for ray reconstruction.
    pub guides: bool,
}

/// `EngineInstance` (208 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuInstance {
    /// Model transform.
    pub world_from_local: [[f32; 4]; 4],
    /// Normal transform.
    pub normal_from_local: [[f32; 4]; 4],
    /// Last frame's model transform, for motion vectors.
    pub previous_world_from_local: [[f32; 4]; 4],
    /// Per-instance values; `x` is the picking id ([`id_hash`]), `y` the
    /// lightmap flags (low 16 bits) and the weight of the local probe
    /// environment (high 16 bits, unorm), `zw` the lightmap atlas region.
    pub params: [u32; 4],
}

/// Frame-wide program variant: the material path (legacy or indirect) and
/// whether surface pipelines are needed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ProgramVariant {
    /// Indirect (native) material layout instead of the legacy one.
    indirect: bool,
    /// Compile surface pipelines for built-in materials too.
    surface: bool,
    guides: bool,
}

impl ProgramVariant {
    /// Program cache slot of lightmapped (native-indirect) programs.
    const LIGHTMAPPED_SLOT: usize = 2;
    /// Two dedicated geometry slots, one for each indirect layout.
    const GEOMETRY_SLOT: usize = 3;
    const SLOTS: usize = 5;

    /// Geometry uses exactly one built-in program per layout.
    fn geometry_slot(self) -> usize {
        Self::GEOMETRY_SLOT + usize::from(self.indirect)
    }

    /// Program cache slot of this variant: 0 for legacy, 1 for indirect, and
    /// [`Self::LIGHTMAPPED_SLOT`] for lightmapped programs. Compilation and
    /// pruning both key on it, so a frame prunes only the slot it fills.
    fn cache_slot(self, lightmapped: bool) -> usize {
        if lightmapped {
            Self::LIGHTMAPPED_SLOT
        } else {
            usize::from(self.indirect)
        }
    }
}

#[derive(Clone, Copy)]
enum ColorPass {
    Opaque,
    Transparent,
    Submerged,
}

struct Program {
    id: u64,
    opaque: wgpu::RenderPipeline,
    transparent: wgpu::RenderPipeline,
    /// The replay wrapper owns the one depth test and attenuation for all materials.
    submerged: std::sync::OnceLock<wgpu::RenderPipeline>,
    /// Surface-material variant of the built-in lit program, built the first
    /// time a view runs screen-space reflections. Custom shaders never have one.
    surface: Option<wgpu::RenderPipeline>,
    guides: Option<wgpu::RenderPipeline>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct TextureKey([u64; 9]);

#[derive(PartialEq, Eq, Hash)]
struct MaterialKey {
    program: u64,
    textures: TextureKey,
    values: [u32; 44],
    indirect: Option<Vec<u32>>,
}

struct Batch {
    mesh: Arc<GpuMesh>,
    program: u64,
    second_stream: bool,
    /// The built-in lit shader (custom shaders have no surface-material output).
    lit: bool,
    material: u32,
    textures: TextureKey,
    instances: std::ops::Range<u32>,
    casts: bool,
    /// Index of the batch's first mesh in the frame's mesh slice.
    source: usize,
}

/// Per-view GPU state of the mesh path.
#[derive(Default)]
pub(crate) struct MeshViewState {
    instances: Option<(wgpu::Buffer, u64, wgpu::BindGroup)>,
    params: Option<(wgpu::Buffer, u64, wgpu::BindGroup)>,
    snapshot: Option<wgpu::Buffer>,
    texture_groups: HashMap<TextureKey, wgpu::BindGroup>,
    models: ModelHistory,
    poses: crate::motion_history::PoseHistory<wgpu::Buffer>,
    prior_vertices: HashMap<u32, wgpu::Buffer>,
    opaque: Vec<Batch>,
    opaque_instances: Vec<GpuInstance>,
    previous_upload: Vec<GpuInstance>,
    staging: Vec<GpuInstance>,
    pub(crate) sources: Vec<usize>,
    pub(crate) upload_stats: crate::instance_upload::UploadStats,
    scratch: Option<crate::visibility::VisibilityScratch>,
    queries: Vec<VisibilityQuery>,
    visibility_batches: Vec<VisibilityBatch>,
    indirect_ranges: Vec<std::ops::Range<usize>>,
    indirect_output: Option<IndirectOutput>,
    occluders: Vec<(Arc<GpuMesh>, u32)>,
    // Shadow casters by run, set when some draw its own shadow mesh.
    shadow_base: Option<Vec<draw::ShadowRun>>,
    masks: HashMap<u32, wgpu::BindGroup>,
    transparent: Vec<Batch>,
    pub draws: usize,
    indirect: bool,
}
impl MeshViewState {
    pub(crate) fn has_transparent(&self) -> bool {
        !self.transparent.is_empty()
    }

    pub(crate) fn queries(&self) -> &[VisibilityQuery] {
        &self.queries
    }
    pub(crate) fn indirect_output(&self) -> Option<&IndirectOutput> {
        self.indirect_output.as_ref()
    }
    pub(crate) fn occluder_count(&self) -> usize {
        self.occluders.len()
    }
    pub(crate) fn candidate_count(&self) -> usize {
        self.queries.len()
    }
    pub(crate) fn indirect_batch_count(&self) -> usize {
        self.visibility_batches.len()
    }
    pub(crate) fn commit_scene(&mut self) {
        self.models.commit();
        self.poses.commit();
        self.prior_vertices.clear();
    }

    pub(crate) fn abort_scene(&mut self) {
        self.models.abort();
        self.poses.abort();
        self.prior_vertices.clear();
    }
    pub(crate) fn invalidate_material_bindings(&mut self) {
        self.texture_groups.clear();
        self.masks.clear();
        self.params = None;
    }
}

/// Fixed pipelines. Solid draws share the layout but never sample coverage.
struct PassPipelines {
    shadow: wgpu::RenderPipeline,
    motion: wgpu::RenderPipeline,
    deformed: wgpu::RenderPipeline,
    reset_motion: wgpu::RenderPipeline,
    normals: wgpu::RenderPipeline,
    occluder_depth: wgpu::RenderPipeline,
    diagnostic: wgpu::RenderPipeline,
}

/// Why a source failed to compile: legacy layout, then native-indirect layout.
type CompileFailures = [Option<crate::Error>; 2];

/// Shared programs and pipelines of the mesh path.
pub(crate) struct MeshRenderer {
    pipeline_layout: wgpu::PipelineLayout,
    indirect_pipeline_layout: Option<wgpu::PipelineLayout>,
    pub(crate) batching: bool,
    pub(crate) incremental: bool,
    uniform_alignment: u32,
    black_cube: Option<wgpu::TextureView>,
    black_lightmap: Option<wgpu::TextureView>,
    /// Legacy, native-indirect and lightmapped (native-indirect) programs.
    programs: [HashMap<u64, Program>; ProgramVariant::SLOTS],
    next_program: u64,
    /// Material sources by id, with the failure of each layout's program.
    sources: SourceCache<CompileFailures>,
    /// Zero coverage for custom draws, using the legacy or indirect layout.
    clear_guides: [Option<wgpu::RenderPipeline>; 2],
    solid: PassPipelines,
    mask_layout: wgpu::BindGroupLayout,
    solid_group: wgpu::BindGroup,
    cutout: Option<PassPipelines>,
    shadow_layout: wgpu::BindGroupLayout,
    shadow_index: (wgpu::Buffer, wgpu::BindGroup),
    sampler: wgpu::Sampler,
    white: Arc<GpuTexture>,
    neutral_map: Option<Arc<GpuMaterialMap>>,
}

impl GpuInstance {
    fn zeroed_instance() -> Self {
        bytemuck::Zeroable::zeroed()
    }
}

// Keep the existing 0/1 presence flag for custom materials. Only the built-in
// shader gets the extra encoding tag for a two-channel normal.
fn normal_map_tag(format: Option<wgpu::TextureFormat>, shader: Option<&str>) -> f32 {
    match (format, shader) {
        (None, _) => 0.0,
        (Some(wgpu::TextureFormat::Bc5RgUnorm), None) => 2.0,
        (Some(_), _) => 1.0,
    }
}

/// `EngineMaterial` (tint, options) and `maps` of a mesh.
fn material_values(mesh: &SceneMesh<'_>) -> ([f32; 40], [f32; 4]) {
    let p = &mesh.params;
    let flag = |b: bool| if b { 1.0 } else { 0.0 };
    let mut material = [0.0; 40];
    material[..8].copy_from_slice(&[
        p.tint[0],
        p.tint[1],
        p.tint[2],
        p.tint[3],
        flag(p.unlit),
        p.metallic,
        p.roughness,
        flag(p.receive_shadows),
    ]);
    material[18] = p.alpha_cutoff.unwrap_or(-1.0);
    material[19] = flag(mesh.emissive_map.is_some());
    material[20..23].copy_from_slice(&p.emissive);
    material[23] = if mesh.occlusion_map.is_some() {
        p.occlusion_strength
    } else {
        0.0
    };
    if let Some(glass) = p.glass
        && glass.transmission > 0.0
    {
        material[32] = glass.transmission;
        material[33] = glass.ior;
        material[34] = glass.thickness;
        material[35] = flag(glass.quality == GlassQuality::Refract);
        material[36..39].copy_from_slice(&glass.absorption);
    }
    if let Some(layers) = p.layers
        && mesh.shader.is_none()
        && !p.unlit
        && (layers.clear_coat > 0.0 || layers.sheen > 0.0)
    {
        material[24] = layers.clear_coat;
        material[25] = layers.coat_roughness;
        material[28..31].copy_from_slice(&layers.sheen_tint);
        material[31] = layers.sheen;
    }
    if let Some(s) = p.subsurface
        && mesh.shader.is_none()
        && !p.unlit
        && s.strength > 0.0
    {
        material[8..11].copy_from_slice(&s.distance);
        material[11] = s.strength;
        material[12..15].copy_from_slice(&s.tint);
        material[15] = match s.quality {
            SubsurfaceQuality::Low | SubsurfaceQuality::Geometry => 4.0,
            SubsurfaceQuality::High => 12.0,
        };
        material[16] = s.thickness.unwrap_or(-1.0);
        material[17] = flag(s.thickness_from_red);
    }
    (
        material,
        [
            normal_map_tag(
                mesh.normal_map.as_ref().map(|t| t.texture.format()),
                mesh.shader,
            ),
            p.normal_scale,
            flag(mesh.metallic_roughness.is_some()),
            flag(p.transparent),
        ],
    )
}

/// Checks a mesh's lightmap binding against the draw and the view's indirect set.
fn validate_lightmap(
    mesh: &SceneMesh<'_>,
    binding: &LightmapBinding,
    indirect: Option<&IndirectScene>,
) -> Result<()> {
    ensure!(
        mesh.shader.is_none(),
        "lightmaps apply only to the built-in lit shader, not to custom material shaders"
    );
    let scene = indirect.context("a lightmap needs an indirect scene configured on the view")?;
    scene.lightmap(binding)?;
    ensure!(
        mesh.mesh.has_uv2(),
        "the mesh has no second UV set (UV2) to address the lightmap"
    );
    Ok(())
}

/// Range checks of the built-in material values.
///
/// # Errors
///
/// Returns [`Error::Invalid`](crate::Error::Invalid) if a value is not finite or
/// out of range.
pub fn validate_params(params: &MaterialParams) -> Result<()> {
    ensure!(
        params
            .alpha_cutoff
            .is_none_or(|cutoff| !params.transparent && (0.0..=1.0).contains(&cutoff)),
        "alpha_cutoff requires an opaque draw and a threshold in 0..1"
    );
    ensure!(
        params.emissive.iter().all(|v| (0.0..=65504.0).contains(v))
            && (0.0..=1.0).contains(&params.occlusion_strength),
        "invalid emissive factor or occlusion strength"
    );
    ensure!(
        params.layers.is_none_or(MaterialLayers::valid),
        "coat and sheen values must be in 0..1"
    );
    if let Some(glass) = params.glass {
        ensure!(
            glass.valid()
                && (glass.transmission == 0.0
                    || (params.transparent && !params.unlit && params.metallic == 0.0)),
            "glass needs bounded settings and a transparent lit dielectric"
        );
    }
    if let Some(profile) = params.subsurface {
        ensure!(
            profile
                .distance
                .into_iter()
                .chain(profile.tint)
                .chain(profile.thickness)
                .chain([profile.strength])
                .all(|v| (0.0..=1.0).contains(&v))
                && (profile.quality != SubsurfaceQuality::Geometry || profile.thickness.is_none())
                && (!profile.thickness_from_red || profile.thickness.is_some()),
            "subsurface factors and distances must be in 0..1 and mapped thickness requires a scale. Geometry measures thickness and rejects a scale"
        );
    }
    ensure!(
        params
            .tint
            .iter()
            .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
            && (0.0..=1.0).contains(&params.metallic)
            && (0.0..=1.0).contains(&params.roughness)
            && params.normal_scale.is_finite()
            && (0.0..=10.0).contains(&params.normal_scale),
        "material values must be finite: tint, metallic and roughness in 0..1, normal scale in 0..10"
    );
    Ok(())
}

/// FNV-1a of a draw id (the `EngineInstance.params.x` picking id).
pub fn id_hash(id: &str) -> u32 {
    id.bytes().fold(0x811c_9dc5u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}

#[cfg(test)]
mod tests {
    use super::{ProgramVariant, normal_map_tag};
    use std::collections::HashSet;

    #[test]
    fn only_a_builtin_bc5_normal_requests_z_reconstruction() {
        use wgpu::TextureFormat::{Bc5RgUnorm, Bc7RgbaUnorm, Rgba8UnormSrgb};
        assert_eq!(normal_map_tag(None, None), 0.0);
        assert_eq!(normal_map_tag(Some(Bc5RgUnorm), None), 2.0);
        assert_eq!(normal_map_tag(Some(Bc5RgUnorm), Some("custom")), 1.0);
        for format in [Rgba8UnormSrgb, Bc7RgbaUnorm] {
            assert_eq!(normal_map_tag(Some(format), None), 1.0);
        }
    }

    /// Slots of the three program caches a frame can fill or prune.
    fn slots(surface: bool) -> [usize; 5] {
        let legacy = ProgramVariant {
            indirect: false,
            surface,
            guides: false,
        };
        let indirect = ProgramVariant {
            indirect: true,
            surface,
            guides: false,
        };
        [
            legacy.cache_slot(false),
            indirect.cache_slot(false),
            indirect.cache_slot(true),
            legacy.geometry_slot(),
            indirect.geometry_slot(),
        ]
    }

    /// Pruning keys on `cache_slot(false)` of the frame's variant. If legacy,
    /// indirect and lightmapped programs shared a slot, views alternating
    /// between paths would evict each other's pipelines every frame.
    #[test]
    fn program_variants_keep_disjoint_cache_slots() {
        for surface in [false, true] {
            let slots = slots(surface);
            let distinct: HashSet<usize> = slots.into_iter().collect();
            assert_eq!(distinct.len(), slots.len(), "slots collide: {slots:?}");
            assert_eq!(slots[2], ProgramVariant::LIGHTMAPPED_SLOT);
            // Every slot indexes the renderer's program cache array.
            assert!(
                slots.iter().all(|&slot| slot < ProgramVariant::SLOTS),
                "slot out of range: {slots:?}"
            );
        }
    }

    /// Surface pipelines are attached to an existing program, so the surface
    /// flag must not move a program into another cache slot.
    #[test]
    fn surface_flag_does_not_change_cache_slot() {
        assert_eq!(slots(false), slots(true));
    }
}
