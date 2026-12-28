//! The 3D frame: per-view state, stage execution and host hooks.

use crate::builtin::mesh::{MeshRenderer, MeshViewState};
use crate::builtin::passes::{OutputPass, UpscalePass};
use crate::builtin::ssr::SsrPass;
use crate::context::{FeatureSetup, OutputTarget, PipelineLayouts};
use crate::error::{Context, Result, ensure};
use crate::feature::{FeatureBody, FeatureRegistry, PipelineFeature, Stage};
use crate::lighting::{LightingRenderer, ViewLighting};
use crate::particles::{
    ParticleEmitter, ParticleReadback, ParticleReport, ParticleTick, ParticleTickReport,
    ParticleViewReport,
};
use crate::shader::ShaderComposer;
use crate::shadows::ShadowAtlasConfig;
use crate::targets::{CompositeTargets, FrameTargets, Target};
use crate::view::{VIEW_UNIFORM_BYTES, ViewData, ViewHistory, ViewId};
use crate::visibility::{HiZIndirect, VisibilityReport};
use engine_render_hiz::{HiZKernel, HiZView};
use engine_render_wgpu::GpuContext;
use std::collections::HashMap;
use std::sync::Mutex;

mod host;
mod presentation;
mod readback;
mod setup;
mod shadow;
mod view;
mod view_stages;
mod view_targets;

pub use host::{HostStages, HostUpscale, NoHost, SceneFrame, SceneTextures, ViewReport};
use presentation::{finish_presentation, presentation_io};
pub use readback::{AutoExposureState, HdrImage};
pub use setup::builtin_registry;
use setup::layouts;

/// Stable names of the built-in features.
pub mod names {
    /// Prepare stage: the light cluster grid (compute). Disabled, every
    /// fragment loops over all uploaded local lights.
    pub const CLUSTERS: &str = "engine.lights.clusters";
    /// Shadow stage: shadow casters into the view's shadow atlas.
    pub const SHADOWS: &str = "engine.shadows";
    /// Prepass stage: world normals, when a running feature needs them.
    pub const NORMALS: &str = "engine.prepass.normals";
    /// Optional prepass of opaque material inputs for ray reconstruction.
    pub const RT_GUIDES: &str = "engine.prepass.rt_guides";
    /// Prepass stage: motion vectors, when a feature or the host needs them.
    pub const MOTION: &str = "engine.prepass.motion";
    /// Certified current-frame depth pass for camera Hi-Z culling.
    pub const HIZ_DEPTH: &str = "engine.hiz.depth";
    /// Opt-in current-frame Hi-Z queries and opaque indirect draws.
    pub const HIZ_VISIBILITY: &str = "engine.hiz.visibility";
    /// Opaque stage: opaque engine meshes (instanced).
    pub const OPAQUE: &str = "engine.opaque";
    /// OpaqueEffects stage: shaded normal, roughness, F0 and the opaque pass's
    /// specular of the built-in lit materials, for `engine.ssr`. Runs only
    /// while `engine.ssr` does.
    pub const SURFACE_MATERIAL: &str = "engine.surface_material";
    /// OpaqueEffects stage: screen-space reflections over the opaque scene
    /// colour. Disabled by default; superseded by [`RT_REFLECTIONS`].
    pub const SSR: &str = "engine.ssr";
    /// The hardware ray-traced reflection feature registered by the desktop
    /// host. Enabled in a view, it replaces `engine.ssr` there; the host enables it
    /// only when it can ray trace.
    pub const RT_REFLECTIONS: &str = "engine.rt.reflections";
    /// Transparent stage: blended engine meshes, back to front.
    pub const TRANSPARENT: &str = "engine.transparent";
    /// Transparent stage, after `engine.transparent`: GPU particle billboards
    /// (docs/rendering-particles.md). Turns itself on for views while any
    /// emitter holds spawned particles, unless the view disables it.
    pub const PARTICLES: &str = "engine.particles";
    /// Upscale stage: bilinear resample when render and output sizes differ.
    pub const UPSCALE: &str = "engine.upscale";
    /// Tonemap stage: the default output operator (linear clamp). Required.
    pub const OUTPUT: &str = "engine.output";
    /// PostProcess stage: exposure (manual or auto), bloom and HDR colour
    /// grading. Runs for views with [`crate::ViewData::post`] set.
    pub const POST: &str = "engine.post";
    /// Tonemap stage: tonemapping, vignette, grain and the target encode,
    /// superseding `engine.output`. Runs for views with
    /// [`crate::ViewData::post`] set.
    pub const TONEMAP: &str = "engine.tonemap";
    /// OpaqueEffects stage: projected decals onto scene depth, applied to
    /// the lit scene colour (docs/rendering-decals.md). Off by default; a
    /// non-empty [`crate::ViewData::decals`] turns it on.
    pub const DECALS: &str = "engine.decals";
    /// Opaque stage, before `engine.opaque`: the normal and roughness response
    /// of the decals, which the built-in lit material applies before it is lit
    /// (docs/rendering-decals.md). Off by default; a decal with such a response
    /// turns it on while [`DECALS`] is on.
    pub const DECALS_MATERIAL: &str = "engine.decals.material";
    /// Overlay stage: the host's 2D sprites/UI (a host-executed node).
    pub const SPRITES: &str = "engine.sprites";
}

struct ViewState {
    targets: Option<FrameTargets>,
    history: ViewHistory,
    mesh: MeshViewState,
    hiz_view: Option<HiZView>,
    hiz_active: bool,
    /// The certified occluder depth of this frame was written.
    hiz_depth_ready: bool,
    hiz_report: VisibilityReport,
    uniform: wgpu::Buffer,
    /// Light list, shadows, atlas, clusters and the `engine::view` groups.
    lighting: ViewLighting,
    shadow_work: shadow::ShadowWork,
    report: ViewReport,
    committed_report: Option<ViewReport>,
    final_hdr: Option<wgpu::Texture>,
    scene_index: usize,
    scene_readable: bool,
    committed_evaluation_id: Option<u64>,
    reset_next: bool,
    composite: Option<CompositeTargets>,
    /// Tonemapped, UI-free source retained across late presentation attempts.
    display_base: Option<Target>,
    committed_view: Option<ViewData>,
}

impl ViewState {
    fn new(gpu: &GpuContext, layouts: &PipelineLayouts, lighting: &LightingRenderer) -> Self {
        let uniform = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("engine view"),
            size: VIEW_UNIFORM_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let lighting = ViewLighting::new(gpu, layouts, lighting, &uniform);
        Self {
            targets: None,
            history: ViewHistory::default(),
            mesh: MeshViewState::default(),
            hiz_view: None,
            hiz_active: false,
            hiz_depth_ready: false,
            hiz_report: VisibilityReport::default(),
            uniform,
            lighting,
            shadow_work: shadow::ShadowWork::default(),
            report: ViewReport::default(),
            committed_report: None,
            final_hdr: None,
            scene_index: 0,
            scene_readable: false,
            committed_evaluation_id: None,
            reset_next: false,
            composite: None,
            display_base: None,
            committed_view: None,
        }
    }
}

/// The threads to create `items` device objects on. wgpu's GL backend takes one context
/// lock for every device call, holds it while it compiles and links, and panics when a
/// thread has waited about a second for it, so GL creates everything on one thread.
fn workers(backend: wgpu::Backend, items: usize) -> usize {
    if backend == wgpu::Backend::Gl || items < 2 {
        return 1;
    }
    // At least two, so that a machine with one core still overlaps the waits.
    std::thread::available_parallelism()
        .map_or(2, std::num::NonZero::get)
        .clamp(2, items)
}

/// Run `job` on every item, on several threads when `backend` allows it, and return the
/// results in the order of the items. A panic of a job is passed on.
fn concurrently<I: Send, T: Send>(
    backend: wgpu::Backend,
    items: Vec<I>,
    job: impl Fn(I) -> T + Sync,
) -> Vec<T> {
    let workers = workers(backend, items.len());
    if workers == 1 {
        return items.into_iter().map(job).collect();
    }
    let queue = Mutex::new(items.into_iter().enumerate());
    let next = || {
        queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .next()
    };
    let mut done: Vec<(usize, T)> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    while let Some((index, item)) = next() {
                        done.push((index, job(item)));
                    }
                    done
                })
            })
            .collect();
        handles.into_iter().flat_map(joined).collect()
    });
    done.sort_unstable_by_key(|(index, _)| *index);
    done.into_iter().map(|(_, result)| result).collect()
}

/// The result of a scoped thread; its panic continues on this one.
fn joined<T>(handle: std::thread::ScopedJoinHandle<'_, T>) -> T {
    handle
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

/// Create one device object for each item, each on its own thread (on GL one after
/// another, see [`workers`]). wgpu keeps error scopes per thread and nests them, so each
/// item has its own and no error reaches the scope of another.
pub(crate) fn create_concurrently<I: Send, T: Send, const N: usize>(
    device: &wgpu::Device,
    items: [I; N],
    create: impl Fn(&wgpu::Device, I) -> T + Sync,
) -> [Result<T>; N] {
    let create = &create;
    let one = move |item: I| crate::scoped(device, || Ok(create(device, item)));
    if workers(device.adapter_info().backend, N) == 1 {
        return items.map(one);
    }
    std::thread::scope(|scope| items.map(|item| scope.spawn(move || one(item))).map(joined))
}

impl FeatureSetup<'_> {
    /// Create the pipelines of a feature on one thread each, so that the shader compiler
    /// works on all of them at once. A rejected one is the `Err` in its place: errors
    /// on those threads do not reach an error scope of the caller's thread, so every
    /// result has to be looked at.
    pub fn create_concurrently<I: Send, T: Send, const N: usize>(
        &self,
        items: [I; N],
        create: impl Fn(&wgpu::Device, I) -> T + Sync,
    ) -> [Result<T>; N] {
        create_concurrently(&self.gpu.device, items, create)
    }
}

/// Move the implementations that `from` holds into their places in `into`.
fn adopt(into: &mut FeatureRegistry, from: FeatureRegistry) {
    for registered in from.features {
        if registered.prepared
            && let Some(slot) = into
                .features
                .iter_mut()
                .find(|r| r.descriptor.name == registered.descriptor.name)
        {
            *slot = registered;
        }
    }
}

/// The built-in passes of a new pipeline.
struct BuiltIns {
    mesh: MeshRenderer,
    hiz: Option<(HiZKernel, HiZIndirect)>,
    output: OutputPass,
    composite_copy: OutputPass,
    upscale: UpscalePass,
    ssr: SsrPass,
    particles: std::sync::Arc<crate::particles::ParticleShared>,
    lighting: LightingRenderer,
}

impl BuiltIns {
    /// Create the built-in passes and put the built-in features into `registry`. Each
    /// compiles its shaders on a thread of its own, because DX12's compiler takes seconds
    /// per pipeline. A thread has its own error scopes, so a rejected shader is still
    /// reported against the part that owns it. `started` is called on each thread.
    fn new(
        setup: &FeatureSetup<'_>,
        registry: &mut FeatureRegistry,
        post: &std::sync::Arc<crate::post::PostShared>,
        decals: &std::sync::Arc<crate::decals::DecalShared>,
        started: &(dyn Fn() + Sync),
    ) -> Result<Self> {
        let (gpu, layouts) = (setup.gpu, setup.layouts);
        let device = &gpu.device;
        let serial = workers(gpu.adapter.get_info().backend, 2) == 1;
        std::thread::scope(|scope| {
            let spawner = Spawner {
                scope,
                started,
                serial,
            };
            let mesh = spawner.spawn(|| {
                MeshRenderer::new(gpu, layouts).context("creating the built-in mesh path")
            });
            let hiz = spawner.spawn(|| -> Option<(HiZKernel, HiZIndirect)> {
                let kernel = HiZKernel::new(gpu).ok()?;
                Some((kernel, HiZIndirect::new(gpu).ok()?))
            });
            let output = spawner.spawn(|| OutputPass::new(device));
            let composite_copy = spawner.spawn(|| OutputPass::new(device));
            let upscale = spawner.spawn(|| UpscalePass::new(device));
            let ssr = spawner.spawn(|| {
                SsrPass::new(device, &layouts.view)
                    .context("creating the screen-space reflection pass")
            });
            let post_part = spawner.spawn(|| {
                installed(|own| crate::post::install(own, setup, post.clone()))
                    .context("creating the post-processing stack")
            });
            let decal_part = spawner.spawn(|| {
                installed(|own| crate::decals::install(own, setup, decals.clone()))
                    .context("creating the decal passes")
            });
            let particles = spawner.spawn(|| {
                crate::scoped(device, || crate::particles::ParticleShared::new(setup))
                    .context("creating the particle passes")
            });
            let lighting = spawner
                .spawn(|| LightingRenderer::new(gpu).context("creating the lighting passes"));
            // Joined in the order of creation, so that the first failure is reported.
            let mesh = mesh.join()?;
            let output = output.join()?;
            let composite_copy = composite_copy.join()?;
            let upscale = upscale.join()?;
            let ssr = ssr.join()?;
            adopt(registry, post_part.join()?);
            adopt(registry, decal_part.join()?);
            let particles = std::sync::Arc::new(particles.join()?);
            crate::particles::install(registry, particles.clone())
                .context("registering the particle pass")?;
            Ok(Self {
                mesh,
                hiz: hiz.join(),
                output,
                composite_copy,
                upscale,
                ssr,
                particles,
                lighting: lighting.join()?,
            })
        })
    }
}

/// Starts the jobs of the built-in passes, calling `started` on the thread of each.
struct Spawner<'scope, 'env> {
    scope: &'scope std::thread::Scope<'scope, 'env>,
    started: &'scope (dyn Fn() + Sync),
    /// Run each job at once on this thread.
    serial: bool,
}

impl<'scope> Spawner<'scope, '_> {
    fn spawn<T: Send + 'scope>(&self, job: impl FnOnce() -> T + Send + 'scope) -> Job<'scope, T> {
        let started = self.started;
        if self.serial {
            started();
            return Job::Done(job());
        }
        Job::Running(self.scope.spawn(move || {
            started();
            job()
        }))
    }
}

/// One job of [`Spawner`].
enum Job<'scope, T> {
    Done(T),
    Running(std::thread::ScopedJoinHandle<'scope, T>),
}

impl<T> Job<'_, T> {
    fn join(self) -> T {
        match self {
            Self::Done(value) => value,
            Self::Running(handle) => joined(handle),
        }
    }
}

/// The built-in descriptors with what `install` put into them.
fn installed(install: impl FnOnce(&mut FeatureRegistry) -> Result<()>) -> Result<FeatureRegistry> {
    let mut registry = builtin_registry()?;
    install(&mut registry)?;
    Ok(registry)
}

/// View id of the overlay-only state used for frames without a 3D view.
const OVERLAY_ONLY: ViewId = ViewId(u64::MAX);

/// The 3D renderer: registered features plus built-ins, per-view state,
/// and stage execution. Built on a shared [`GpuContext`].
///
/// ```no_run
/// use engine_render_pipeline::{GpuContext, ScenePipeline};
///
/// let gpu = pollster::block_on(GpuContext::headless())?;
/// let pipeline = ScenePipeline::new(gpu)?;
/// # drop(pipeline);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub struct ScenePipeline {
    gpu: GpuContext,
    layouts: PipelineLayouts,
    composer: ShaderComposer,
    registry: FeatureRegistry,
    post: std::sync::Arc<crate::post::PostShared>,
    decals: std::sync::Arc<crate::decals::DecalShared>,
    particles: std::sync::Arc<crate::particles::ParticleShared>,
    mesh: MeshRenderer,
    hiz: Option<(HiZKernel, HiZIndirect)>,
    output: OutputPass,
    composite_copy: OutputPass,
    upscale: UpscalePass,
    ssr: SsrPass,
    views: HashMap<ViewId, ViewState>,
    next_evaluation_id: u64,
    indirect: HashMap<ViewId, std::sync::Arc<crate::indirect::IndirectScene>>,
    shadow_alignment: u32,
    lighting: LightingRenderer,
    atlas: ShadowAtlasConfig,
    shadow_culling: bool,
    shadow_timing: bool,
    presentation_sequence: bool,
    presentation_sequence_features: Vec<usize>,
    /// The threads that created the built-in pipelines, for tests.
    #[cfg(test)]
    start_threads: std::collections::HashSet<std::thread::ThreadId>,
}

impl ScenePipeline {
    /// Create the pipeline and its built-in features on `gpu`.
    ///
    /// # Errors
    ///
    /// Returns an error if a built-in pipeline or feature cannot be created, for
    /// example on a GPU validation error.
    pub fn new(gpu: GpuContext) -> Result<Self> {
        let device = &gpu.device;
        let layouts = layouts(device);
        let mut registry = builtin_registry()?;
        let composer = ShaderComposer::new();
        let post = std::sync::Arc::new(crate::post::PostShared::default());
        let decals = std::sync::Arc::new(crate::decals::DecalShared::default());
        #[cfg(test)]
        let start_threads = Mutex::new(std::collections::HashSet::new());
        let record_thread = || {
            #[cfg(test)]
            if let Ok(mut threads) = start_threads.lock() {
                threads.insert(std::thread::current().id());
            }
        };
        let setup = FeatureSetup {
            gpu: &gpu,
            layouts: &layouts,
            composer: &composer,
        };
        let BuiltIns {
            mesh,
            hiz,
            output,
            composite_copy,
            upscale,
            ssr,
            particles,
            lighting,
        } = BuiltIns::new(&setup, &mut registry, &post, &decals, &record_thread)?;
        #[cfg(test)]
        let start_threads = start_threads
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let shadow_alignment = device.limits().min_uniform_buffer_offset_alignment.max(16);
        Ok(Self {
            gpu,
            layouts,
            composer,
            registry,
            post,
            decals,
            particles,
            mesh,
            hiz,
            output,
            composite_copy,
            upscale,
            ssr,
            views: HashMap::new(),
            next_evaluation_id: 0,
            indirect: HashMap::new(),
            shadow_alignment,
            lighting,
            atlas: ShadowAtlasConfig::default(),
            shadow_culling: false,
            shadow_timing: false,
            presentation_sequence: false,
            presentation_sequence_features: Vec::new(),
            #[cfg(test)]
            start_threads,
        })
    }

    /// Disable mesh grouping for a one-draw-per-instance reference render.
    /// Grouping defaults to enabled. Hi-Z can fall back to direct rendering
    /// when the reference plan exceeds its indirect batch limit.
    pub fn set_mesh_batching(&mut self, enabled: bool) {
        self.mesh.batching = enabled;
    }

    /// Enable per-view dirty instance uploads and persistent Hi-Z scratch.
    /// Defaults to full uploads. Switching off releases caches on the next view update.
    pub fn set_incremental_uploads(&mut self, enabled: bool) {
        self.mesh.incremental = enabled;
    }

    /// Instance writes and buffer allocations at the most recent mesh preparation.
    pub fn instance_uploads(&self, view: ViewId) -> Option<crate::instance_upload::UploadStats> {
        self.views.get(&view).map(|state| state.mesh.upload_stats)
    }

    /// Shadow atlas page size and page budget of every view.
    pub fn shadow_atlas(&self) -> ShadowAtlasConfig {
        self.atlas
    }

    /// Replace the shadow atlas configuration.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`](crate::Error::Invalid) for an invalid `config`,
    /// which leaves the previous one.
    pub fn set_shadow_atlas(&mut self, config: ShadowAtlasConfig) -> Result<()> {
        config.validate()?;
        self.atlas = config;
        Ok(())
    }

    /// The device context the pipeline was built on.
    pub fn gpu(&self) -> &GpuContext {
        &self.gpu
    }

    /// The bind group layouts features build against.
    pub fn layouts(&self) -> &PipelineLayouts {
        &self.layouts
    }

    /// Engine WGSL modules; register feature modules here before
    /// registering the features that compose against them.
    pub fn composer_mut(&mut self) -> &mut ShaderComposer {
        &mut self.composer
    }

    /// The WGSL composer with the engine modules.
    pub fn composer(&self) -> &ShaderComposer {
        &self.composer
    }

    /// The registered features.
    pub fn registry(&self) -> &FeatureRegistry {
        &self.registry
    }

    /// Register and prepare one feature.
    ///
    /// # Errors
    ///
    /// Returns the registration errors of [`FeatureRegistry::register`] and the
    /// failures of [`Self::add_features`].
    pub fn register(&mut self, feature: impl PipelineFeature) -> Result<()> {
        let mut registry = FeatureRegistry::default();
        registry.register(feature)?;
        self.add_features(registry)
    }

    /// Prepare every feature of `features` on this device, then add them.
    /// Several features are prepared at the same time on several threads, so a
    /// `prepare` must not depend on the `prepare` of another one having run.
    /// Fails without changes on a preparation error or a name conflict.
    /// During presentation, scene-only features may still be appended (for
    /// example lazy RT prepasses). Existing participant indices remain stable;
    /// adding presentation features would change the pinned set and is rejected.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Context`](crate::Error::Context) naming a feature whose
    /// `prepare` fails, and [`Error::Invalid`](crate::Error::Invalid) for presentation
    /// features during a presentation sequence or a conflict found by
    /// [`FeatureRegistry::absorb`].
    pub fn add_features(&mut self, mut features: FeatureRegistry) -> Result<()> {
        ensure!(
            !self.presentation_sequence
                || features
                    .descriptors()
                    .all(|d| !matches!(d.stage, Stage::Overlay | Stage::Composite)),
            "cannot register presentation features during a presentation sequence"
        );
        let setup = FeatureSetup {
            gpu: &self.gpu,
            layouts: &self.layouts,
            composer: &self.composer,
        };
        let owned: Vec<_> = features
            .features
            .iter_mut()
            .filter_map(|registered| match &mut registered.body {
                FeatureBody::Owned(feature) => Some((
                    &registered.descriptor.name,
                    &mut registered.prepared,
                    feature,
                )),
                _ => None,
            })
            .collect();
        let device = &self.gpu.device;
        // Features prepare at the same time, each in the error scopes of its thread.
        // The first failure in registration order is the one reported.
        let backend = self.gpu.adapter.get_info().backend;
        concurrently(backend, owned, |(name, prepared, feature)| -> Result<()> {
            crate::scoped(device, || Ok(feature.prepare(&setup)?))
                .with_context(|| format!("preparing render feature {name}"))?;
            *prepared = true;
            Ok(())
        })
        .into_iter()
        .collect::<Result<()>>()?;
        self.registry.absorb(features)
    }

    /// What the decal pass did for `view` in its last encoded frame: absent
    /// until `engine.decals` has run for the view, and after the view closes.
    pub fn decal_report(&self, view: ViewId) -> Option<crate::DecalReport> {
        self.decals.reports.lock().ok()?.get(&view).copied()
    }

    /// Opt into per-view cosmetic limits and optional compute pass batching.
    /// Pass `None` to restore the original behavior without resetting pools.
    ///
    /// # Errors
    ///
    /// Returns an error if the shared particle state is poisoned.
    pub fn set_particle_budget(
        &mut self,
        budget: Option<crate::particles::ParticleBudget>,
    ) -> Result<()> {
        self.particles.set_budget(budget)
    }

    /// Request half resolution for these IDs. Only soft alpha emitters also
    /// listed as cosmetics in the active particle budget qualify. Pass an empty
    /// set (the default) to restore full resolution without resetting simulation.
    ///
    /// # Errors
    ///
    /// Returns an error if the shared particle state is poisoned.
    pub fn set_half_resolution_particles(
        &mut self,
        ids: std::collections::BTreeSet<String>,
    ) -> Result<()> {
        self.particles.set_half_resolution(ids)
    }

    /// Advance the GPU particle simulation by one scene tick.
    ///
    /// This is the only call that simulates. It records and submits its own
    /// compute work and is independent of rendering: rendering any number of
    /// views, eyes or presentations of the same tick (including DLSS Frame
    /// Generation presentations) reads the pools without advancing them. A
    /// `tick.id` equal to the last simulated one is a no-op (the report says
    /// `advanced: false`); any other id advances by `tick.dt`. When `tick.origin`
    /// differs from the last one, live particles are first moved into the new local
    /// frame, once, also for a repeated id. `emitters` is
    /// the complete live set: emitters missing from it are freed. All input is
    /// validated first, so an error changes nothing. See
    /// docs/rendering-particles.md.
    ///
    /// # Errors
    ///
    /// Returns an error if the tick or an emitter is invalid or the particle pools
    /// cannot be created.
    pub fn advance_particles(
        &mut self,
        tick: ParticleTick,
        emitters: &[ParticleEmitter],
    ) -> Result<ParticleTickReport> {
        self.particles.advance(&tick, emitters)
    }

    /// Simulated and repeated tick counts, and the live emitters.
    pub fn particle_report(&self) -> ParticleReport {
        self.particles.report()
    }

    /// What `engine.particles` drew for `view` in its last encoded frame;
    /// absent until it has run for the view, and after the view closes or the
    /// feature is off for it.
    pub fn particle_view_report(&self, view: ViewId) -> Option<ParticleViewReport> {
        self.particles.view_report(view)
    }

    /// Blocking readback of one emitter's pool, counters and draw arguments, for
    /// tests and tools. `None` when no live emitter has `id`.
    ///
    /// # Errors
    ///
    /// Returns an error if the GPU readback fails.
    pub fn read_particles(&self, id: &str) -> Result<Option<ParticleReadback>> {
        self.particles.read_back(id)
    }

    /// Blocking readback of the pool slots one emitter draws, in draw order, for
    /// tests and tools: slot order after a tick, and back to front for the last
    /// rendered view when the emitter is alpha blended. `None` when no live
    /// emitter has `id`.
    ///
    /// # Errors
    ///
    /// Returns an error if the GPU readback fails.
    pub fn read_particle_order(&self, id: &str) -> Result<Option<Vec<u32>>> {
        self.particles.read_order(id)
    }

    /// The report of the last frame of `view`.
    pub fn view_report(&self, view: ViewId) -> Option<&ViewReport> {
        self.views.get(&view).map(|s| &s.report)
    }

    /// Last frame's unjittered view-projection of `view` as the next frame
    /// will see it (`current` on the first frame or with `reset`).
    pub fn previous_clip_from_world(
        &self,
        view: ViewId,
        current: glam::Mat4,
        reset: bool,
    ) -> glam::Mat4 {
        self.views
            .get(&view)
            .map_or(current, |state| state.history.previous(current, reset))
    }

    /// Drop a view's targets and history (for example a closed viewport).
    ///
    /// # Panics
    ///
    /// If another thread panicked while holding the post-processing readback lock.
    pub fn forget_view(&mut self, view: ViewId) {
        for entry in &mut self.registry.features {
            if let FeatureBody::Owned(feature) = &mut entry.body {
                feature.forget_view(view);
            }
        }
        self.indirect.remove(&view);
        self.views.remove(&view);
    }

    /// Last submitted scene evaluation for this view; unaffected by late UI failure.
    pub fn committed_scene_id(&self, view: ViewId) -> Option<u64> {
        self.views
            .get(&view)
            .and_then(|state| state.committed_evaluation_id)
    }

    /// Whether the last submitted scene discarded prior temporal inputs.
    pub fn committed_scene_reset(&self, view: ViewId) -> Option<bool> {
        self.views
            .get(&view)?
            .committed_view
            .as_ref()
            .map(|view| view.reset_history)
    }

    /// Configure native material IBL for one view. None restores legacy ambient.
    /// Rejected settings leave the prior configuration unchanged. Resources must
    /// belong to this pipeline device; replacement releases stale material groups.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`](crate::Error::Invalid) for the presentation-only
    /// view, a device whose limits or capabilities do not support material IBL, or
    /// resources of another device.
    pub fn set_indirect(
        &mut self,
        view: ViewId,
        scene: Option<std::sync::Arc<crate::indirect::IndirectScene>>,
    ) -> Result<()> {
        ensure!(
            view != OVERLAY_ONLY,
            "presentation-only view cannot receive scene IBL"
        );
        if let Some(scene) = scene {
            if self
                .indirect
                .get(&view)
                .is_some_and(|current| std::sync::Arc::ptr_eq(current, &scene))
            {
                return Ok(());
            }
            crate::indirect::check_material_limits(&self.gpu.device.limits())?;
            crate::indirect::check_capabilities(&self.gpu)?;
            ensure!(
                self.layouts.indirect_material.is_some(),
                "indirect material layout unavailable"
            );
            ensure!(
                scene.resources().device() == &self.gpu.device,
                "indirect resources belong to another device"
            );
            self.indirect.insert(view, scene);
        } else if self.indirect.remove(&view).is_none() {
            return Ok(());
        }
        if let Some(state) = self.views.get_mut(&view) {
            state.mesh.invalidate_material_bindings();
        }
        Ok(())
    }

    /// Blocking readback diagnostic of `view`'s last compacted opaque camera
    /// draws, for tests and tooling: the survivor count the GPU wrote into
    /// every indirect command, and a depth-disabled replay of those exact
    /// commands at render size. `None` when the last frame used the direct
    /// path.
    ///
    /// # Errors
    ///
    /// Returns an error if replaying the draws or reading the GPU buffers back fails.
    pub fn visibility_diagnostic(
        &self,
        view: ViewId,
    ) -> Result<Option<crate::visibility::VisibilityDiagnostic>> {
        use crate::visibility::diagnostic::{read_rgba8, read_survivors};
        let Some(state) = self.views.get(&view) else {
            return Ok(None);
        };
        let (Some(output), Some(targets)) = (state.mesh.indirect_output(), &state.targets) else {
            return Ok(None);
        };
        let size = targets.render_size;
        let image = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("engine hiz diagnostic image"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let image_view = image.create_view(&Default::default());
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("engine hiz diagnostic"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("engine hiz diagnostic"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &image_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            self.mesh.draw_visibility_diagnostic(
                &mut pass,
                state.lighting.bind_group(),
                &state.mesh,
            )?;
        }
        self.gpu.queue.submit([encoder.finish()]);
        Ok(Some(crate::visibility::VisibilityDiagnostic {
            size,
            batches: read_survivors(&self.gpu, output)?,
            rgba: read_rgba8(&self.gpu, &image)?,
        }))
    }

    /// Render-size targets of `view`'s last frame.
    pub fn targets(&self, view: ViewId) -> Option<&FrameTargets> {
        self.views.get(&view)?.targets.as_ref()
    }

    /// Render one view: scene stages at the render size, upscale, HDR post,
    /// the output operator into `target`, then overlays. Invalid view, light
    /// or mesh data fails before anything is submitted.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`](crate::Error::Invalid) for invalid view, light or
    /// mesh data, [`Error::Context`](crate::Error::Context) naming a failed feature or
    /// host overlay node, and the errors of GPU validation and the other host hooks.
    ///
    /// # Panics
    ///
    /// If another thread panicked while holding the post-processing readback lock, or
    /// if the pipeline selected a scene scratch image it never allocated.
    pub fn render_view(
        &mut self,
        frame: &SceneFrame<'_>,
        target: &OutputTarget,
        host: &mut dyn HostStages,
    ) -> Result<ViewReport> {
        self.render_view_with_visibility(frame, target, host, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::FeatureContext;
    use crate::error::BoxResult;
    use crate::feature::FeatureDescriptor;
    use std::sync::{Arc, Condvar};
    use std::time::Duration;

    #[test]
    fn gl_creates_on_the_calling_thread_and_other_backends_on_several() {
        assert_eq!(workers(wgpu::Backend::Gl, 16), 1);
        for backend in [
            wgpu::Backend::Dx12,
            wgpu::Backend::Vulkan,
            wgpu::Backend::Metal,
        ] {
            assert!(workers(backend, 16) >= 2, "{backend:?}");
            assert_eq!(workers(backend, 1), 1, "{backend:?}");
        }
        let results = concurrently(wgpu::Backend::Gl, vec![1, 2, 3], |value| {
            (value, thread_id())
        });
        assert_eq!(results, [1, 2, 3].map(|value| (value, thread_id())));
    }

    #[test]
    fn jobs_run_at_the_same_time_and_keep_their_order() {
        let here = std::thread::current().id();
        let met = Meeting::default();
        let results = concurrently(wgpu::Backend::Dx12, vec![1, 2], |value| {
            (value, met.both(), thread_id())
        });
        assert_eq!(results.len(), 2);
        assert_eq!((results[0].0, results[1].0), (1, 2));
        assert!(results[0].1 && results[1].1, "the jobs did not overlap");
        assert_ne!(results[0].2, results[1].2);
        assert_eq!(
            concurrently(wgpu::Backend::Dx12, vec![7], |value| (value, thread_id())),
            [(7, here)]
        );
    }

    fn thread_id() -> std::thread::ThreadId {
        std::thread::current().id()
    }

    /// Where two jobs wait for each other; one that runs alone gives up.
    #[derive(Clone, Default)]
    struct Meeting(Arc<(Mutex<u32>, Condvar)>);

    impl Meeting {
        fn both(&self) -> bool {
            let (count, arrived) = &*self.0;
            let mut count = count.lock().unwrap();
            *count += 1;
            arrived.notify_all();
            let (count, _) = arrived
                .wait_timeout_while(count, Duration::from_secs(30), |count| *count < 2)
                .unwrap();
            *count >= 2
        }
    }

    /// A feature whose `prepare` waits for the other one, then creates `shader`.
    struct Probe {
        name: &'static str,
        shader: &'static str,
        met: Meeting,
    }

    impl PipelineFeature for Probe {
        fn descriptor(&self) -> FeatureDescriptor {
            FeatureDescriptor::new(self.name, Stage::Prepare)
        }

        fn prepare(&mut self, setup: &FeatureSetup<'_>) -> BoxResult<()> {
            if !self.met.both() {
                return Err("prepared alone".into());
            }
            let _module = setup
                .gpu
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some(self.name),
                    source: wgpu::ShaderSource::Wgsl(self.shader.into()),
                });
            Ok(())
        }

        fn encode(&mut self, _ctx: &mut FeatureContext<'_>) -> BoxResult<()> {
            Ok(())
        }
    }

    fn probes(first: &'static str, second: &'static str) -> FeatureRegistry {
        let met = Meeting::default();
        let mut registry = FeatureRegistry::default();
        for (name, shader) in [("test.first", first), ("test.second", second)] {
            registry
                .register(Probe {
                    name,
                    shader,
                    met: met.clone(),
                })
                .unwrap();
        }
        registry
    }

    #[test]
    #[ignore = "needs a graphics card"]
    fn built_in_pipelines_are_created_on_several_threads_at_start() {
        let gpu = pollster::block_on(GpuContext::headless()).unwrap();
        let pipeline = ScenePipeline::new(gpu).unwrap();
        assert!(
            pipeline.start_threads.len() > 1,
            "{:?}",
            pipeline.start_threads
        );
        assert!(!pipeline.start_threads.contains(&thread_id()));
        pipeline.gpu().check_errors().unwrap();
    }

    /// Builds a compute pipeline from a module that fails validation, on the pipeline
    /// threads of its setup.
    struct BrokenModule;

    impl PipelineFeature for BrokenModule {
        fn descriptor(&self) -> FeatureDescriptor {
            FeatureDescriptor::new("test.broken-module", Stage::Prepare)
        }

        fn prepare(&mut self, setup: &FeatureSetup<'_>) -> BoxResult<()> {
            let module = setup
                .gpu
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("broken"),
                    source: wgpu::ShaderSource::Wgsl(
                        "@compute @workgroup_size(1) fn main() { let x = undeclared_marker; }"
                            .into(),
                    ),
                });
            let [pipeline] = setup.create_concurrently([&module], |device, module| {
                device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: None,
                    layout: None,
                    module,
                    entry_point: Some("main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    cache: None,
                })
            });
            pipeline?;
            Ok(())
        }

        fn encode(&mut self, _ctx: &mut FeatureContext<'_>) -> BoxResult<()> {
            Ok(())
        }
    }

    #[test]
    #[ignore = "needs a graphics card"]
    fn a_broken_module_is_reported_with_its_diagnostic_not_by_its_pipelines() {
        let gpu = pollster::block_on(GpuContext::headless()).unwrap();
        let mut pipeline = ScenePipeline::new(gpu).unwrap();
        let mut registry = FeatureRegistry::default();
        registry.register(BrokenModule).unwrap();
        let error = format!("{:#}", pipeline.add_features(registry).unwrap_err());
        assert!(error.contains("undeclared_marker"), "{error}");
        pipeline.gpu().check_errors().unwrap();
    }

    #[test]
    #[ignore = "needs a graphics card"]
    fn features_prepare_together_and_a_rejected_shader_names_its_own_feature() {
        const GOOD: &str = "@compute @workgroup_size(1) fn main() {}";
        const BAD: &str = "fn broken( {";
        let gpu = pollster::block_on(GpuContext::headless()).unwrap();
        let mut pipeline = ScenePipeline::new(gpu).unwrap();
        for (first, second, rejected, accepted) in [
            (BAD, GOOD, "test.first", "test.second"),
            (GOOD, BAD, "test.second", "test.first"),
        ] {
            let error = pipeline.add_features(probes(first, second)).unwrap_err();
            let error = format!("{error:#}");
            assert!(
                error.contains(&format!("preparing render feature {rejected}")),
                "{error}"
            );
            assert!(!error.contains(accepted), "{error}");
            assert!(!error.contains("prepared alone"), "{error}");
        }
        // Nothing was added, and no error escaped the threads' scopes.
        pipeline.add_features(probes(GOOD, GOOD)).unwrap();
        pipeline.gpu().check_errors().unwrap();
    }
}
