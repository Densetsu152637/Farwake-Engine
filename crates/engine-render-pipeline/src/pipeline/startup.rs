//! Device startup and scoped parallel construction of the built-in passes.

use super::setup::layouts;
use super::{ScenePipeline, builtin_registry};
use crate::builtin::mesh::MeshRenderer;
use crate::builtin::passes::{OutputPass, UpscalePass};
use crate::builtin::ssr::SsrPass;
use crate::context::FeatureSetup;
use crate::error::{Context, Result};
use crate::feature::FeatureRegistry;
use crate::lighting::LightingRenderer;
use crate::shader::ShaderComposer;
use crate::shadows::ShadowAtlasConfig;
use crate::visibility::HiZIndirect;
use engine_render_hiz::HiZKernel;
use engine_render_wgpu::GpuContext;
use std::collections::HashMap;
use std::sync::Mutex;

/// The threads to create `items` device objects on. wgpu's GL backend takes one context
/// lock for every device call, holds it while it compiles and links, and panics when a
/// thread has waited about a second for it, so GL creates everything on one thread.
pub(super) fn workers(backend: wgpu::Backend, items: usize) -> usize {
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
pub(super) fn concurrently<I: Send, T: Send>(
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
}
