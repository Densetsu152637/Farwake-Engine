//! Per-view particle selection, sorting and billboard draws.
use super::{EmitterGpu, ParticleShared, compute_pass, descriptor};
use crate::context::FeatureContext;
use crate::error::BoxResult;
use crate::feature::{FeatureDescriptor, PipelineFeature};
use crate::instancing::DrawStats;
use crate::particles::collide::DepthCapture;
use crate::particles::resolution::{Layer, compatible};
use crate::particles::shade::{is_shaded, sampled_depth_pass};
use crate::particles::{ParticleBlend, ParticleViewReport};
use crate::view::ViewId;
use std::sync::Arc;

impl ParticleShared {
    fn sort_draws(&self, ctx: &mut FeatureContext<'_>, draws: &[(&EmitterGpu, u32, bool)]) {
        // Additive blending does not depend on the order, and one particle has none.
        let sorted: Vec<_> = draws
            .iter()
            .filter(|(live, slots, _)| live.emitter.blend == ParticleBlend::Alpha && *slots > 1)
            .collect();
        if !sorted.is_empty() {
            let view_from_world = ctx.view.view_from_world();
            let mut pass = compute_pass(ctx.encoder, "engine particles sort");
            for (live, slots, _) in sorted {
                let queue = &self.gpu.queue;
                self.upkeep
                    .sort(queue, &mut pass, &live.list, *slots, view_from_world);
            }
        }
    }

    /// Select the billboard pipeline of `live`, with the group only that one uses.
    fn set_pipeline(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        live: &EmitterGpu,
        scene_depth: &wgpu::TextureView,
        layer: Option<&Layer<'_>>,
    ) {
        let emitter = &live.emitter;
        if is_shaded(emitter) {
            let device = &self.gpu.device;
            let bind = self
                .shade
                .bind_group(device, emitter, &live.shading, scene_depth);
            if layer.is_none() {
                pass.set_pipeline(self.shade.pipeline(emitter.blend));
            }
            pass.set_bind_group(2, &bind, &[]);
        } else {
            pass.set_pipeline(match emitter.blend {
                ParticleBlend::Alpha => &self.alpha,
                ParticleBlend::Additive => &self.additive,
            });
        }
    }
}

pub(super) struct ParticleFeature {
    pub(super) shared: Arc<ParticleShared>,
    pub(super) scratch: Option<crate::targets::Target>,
}

impl PipelineFeature for ParticleFeature {
    fn descriptor(&self) -> FeatureDescriptor {
        descriptor()
    }

    /// The view's depth no longer belongs to the frame it was captured for.
    fn reset_history(&mut self, view: ViewId) {
        self.shared.forget_depth(view);
    }

    fn forget_view(&mut self, view: ViewId) {
        self.shared.forget_view(view);
    }

    fn encode(&mut self, ctx: &mut FeatureContext<'_>) -> BoxResult<()> {
        let shared = self.shared.clone();
        let scene_depth = ctx.depth()?.view.clone();
        let mut state = shared.lock()?;
        let origin = state.origin.unwrap_or_default();
        state.depth = Some(DepthCapture::new(ctx.view, scene_depth.clone(), origin));
        let mut draws: Vec<_> = state
            .emitters
            .values()
            .filter_map(|live| {
                let instances = live.high_water();
                (instances > 0).then_some((live, instances, false))
            })
            .collect();
        let available = draws.len();
        let estimated_pixels = state.budget.as_ref().map(|budget| {
            let inputs = draws.iter().map(|(live, count, _)| (&live.emitter, *count));
            let (keep, pixels) = budget.select(ctx.view, inputs);
            let mut decisions = keep.into_iter();
            draws.retain(|_| decisions.next().unwrap_or(true));
            pixels
        });
        let mut report = ParticleViewReport {
            skipped: available - draws.len(),
            estimated_pixels,
            emitters_drawn: draws.len(),
            instances: draws.iter().map(|(_, n, _)| *n).sum(),
            ..Default::default()
        };
        for (live, _, half) in &mut draws {
            if state.half_resolution.contains(&live.emitter.id) {
                *half = compatible(
                    &live.emitter,
                    state.budget.as_ref(),
                    shared.shade.is_soft(&live.emitter),
                    ctx.view.render_size,
                );
                report.half_resolution += usize::from(*half);
                report.resolution_fallbacks += usize::from(!*half);
            }
        }
        if report.half_resolution == 0 {
            self.scratch = None;
        }
        shared.sort_draws(ctx, &draws);
        // Never move an alpha draw across a sharp draw to fill a layer.
        let device = &shared.gpu.device;
        for group in draws.chunk_by(|a, b| a.2 == b.2) {
            let layer = group[0].2.then(|| {
                Layer::prepare(
                    &shared.shade.reduced,
                    device,
                    &mut self.scratch,
                    ctx.view.render_size,
                )
            });
            let soft = group
                .iter()
                .any(|(live, _, _)| shared.shade.is_soft(&live.emitter));
            let mut pass = if let Some(layer) = &layer {
                layer.begin(ctx.encoder)
            } else if soft {
                sampled_depth_pass(ctx, "engine particles")?
            } else {
                ctx.scene_pass("engine particles")?
            };
            pass.set_bind_group(0, ctx.view_bind_group, &[]);
            for (live, instances, _) in group {
                shared.set_pipeline(&mut pass, live, &scene_depth, layer.as_ref());
                pass.set_bind_group(1, &live.draw_bind, &[]);
                if shared.upkeep.indirect {
                    pass.draw_indirect(&live.list.args, 0);
                } else {
                    // Entries past the live ones collapse in the vertex shader.
                    pass.draw(0..6, 0..*instances);
                }
            }
            drop(pass);
            if let Some(layer) = layer {
                layer.composite(device, ctx, &scene_depth)?;
                report.composites += 1;
            }
        }
        if !draws.is_empty() {
            ctx.record_draws(DrawStats {
                draw_calls: draws.len() + report.composites,
                instances: report.instances as usize + report.composites,
            });
        }
        if let Ok(mut views) = shared.views.lock() {
            views.insert(ctx.view.id, report);
        }
        Ok(())
    }
}
