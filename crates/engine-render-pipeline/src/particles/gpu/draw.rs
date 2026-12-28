//! Per-view particle selection, sorting and billboard draws.
use super::{EmitterGpu, ParticleShared, State, compute_pass, descriptor};
use crate::context::FeatureContext;
use crate::error::{BoxResult, Result};
use crate::feature::{FeatureDescriptor, PipelineFeature};
use crate::instancing::DrawStats;
use crate::particles::collide::DepthCapture;
use crate::particles::resolution::{Layer, compatible};
use crate::particles::shade::{is_shaded, sampled_depth_pass};
use crate::particles::{MAX_EMITTERS, ParticleBlend, ParticleViewReport};
use crate::view::{ViewData, ViewId};
use std::sync::Arc;

type Draw<'a> = (&'a EmitterGpu, u32, bool);

/// The budget decision in stable emitter order. A view owns the pools until both
/// halves are encoded. This contains no GPU handles and never outlives the frame.
#[derive(Clone, Copy)]
pub(crate) struct ParticleSelection {
    keep: [bool; MAX_EMITTERS],
    estimated_pixels: Option<u64>,
}

impl State {
    fn active(&self) -> impl Iterator<Item = (&EmitterGpu, u32)> {
        self.emitters.values().filter_map(|live| {
            let slots = live.high_water();
            (slots != 0).then_some((live, slots))
        })
    }

    fn select(&self, view: &ViewData) -> ParticleSelection {
        let mut keep = [true; MAX_EMITTERS];
        let estimated_pixels = self.budget.as_ref().map(|budget| {
            let inputs = self.active().map(|(live, count)| (&live.emitter, count));
            let (mask, pixels) = budget.select(view, inputs);
            keep = mask;
            pixels
        });
        ParticleSelection {
            keep,
            estimated_pixels,
        }
    }

    fn draws(&self, selected: ParticleSelection) -> Vec<Draw<'_>> {
        self.active()
            .zip(selected.keep)
            .filter_map(|((live, slots), keep)| keep.then_some((live, slots, false)))
            .collect()
    }

    fn view_draws(
        &self,
        shared: &ParticleShared,
        ctx: &FeatureContext<'_>,
    ) -> (Vec<Draw<'_>>, ParticleViewReport) {
        let split = ctx.io.refraction.as_ref().and_then(|r| r.particles);
        let selected = split.unwrap_or_else(|| self.select(ctx.view));
        let mut draws = self.draws(selected);
        let mut report = ParticleViewReport {
            skipped: selected.keep.iter().filter(|&&keep| !keep).count(),
            estimated_pixels: selected.estimated_pixels,
            emitters_drawn: draws.len(),
            instances: draws.iter().map(|(_, n, _)| *n).sum(),
            ..Default::default()
        };
        for (live, _, half) in &mut draws {
            if self.half_resolution.contains(&live.emitter.id) {
                // One representative texel cannot split a waterline correctly.
                *half = split.is_none()
                    && compatible(
                        &live.emitter,
                        self.budget.as_ref(),
                        shared.shade.is_soft(&live.emitter),
                        ctx.view.render_size,
                    );
                report.half_resolution += usize::from(*half);
                report.resolution_fallbacks += usize::from(!*half);
            }
        }
        (draws, report)
    }
}

impl ParticleShared {
    /// Select and sort once for the two draws in a split view. No tick, collision
    /// depth update, view report or layer composite belongs to the first draw.
    pub(crate) fn prepare_refraction(
        &self,
        ctx: &mut FeatureContext<'_>,
    ) -> Result<Option<ParticleSelection>> {
        let state = self.lock()?;
        let selected = state.select(ctx.view);
        let draws = state.draws(selected);
        if draws.is_empty() {
            return Ok(None);
        }
        self.sort_draws(ctx, &draws);
        Ok(Some(selected))
    }

    pub(crate) fn draw_refracted(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        selected: ParticleSelection,
        scene_depth: &wgpu::TextureView,
    ) -> Result<DrawStats> {
        let state = self.lock()?;
        let draws = state.draws(selected);
        self.draw_group(pass, &draws, scene_depth, None);
        Ok(DrawStats {
            draw_calls: draws.len(),
            instances: draws.iter().map(|(_, n, _)| *n as usize).sum(),
        })
    }

    fn draw_group(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        group: &[Draw<'_>],
        scene_depth: &wgpu::TextureView,
        layer: Option<&Layer<'_>>,
    ) {
        for (live, instances, _) in group {
            self.set_pipeline(pass, live, scene_depth, layer);
            pass.set_bind_group(1, &live.draw_bind, &[]);
            if self.upkeep.indirect {
                pass.draw_indirect(&live.list.args, 0);
            } else {
                // Entries past the live ones collapse in the vertex shader.
                pass.draw(0..6, 0..*instances);
            }
        }
    }
}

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
        let (draws, mut report) = state.view_draws(&shared, ctx);
        if report.half_resolution == 0 {
            self.scratch = None;
        }
        if ctx
            .io
            .refraction
            .as_ref()
            .is_none_or(|r| r.particles.is_none())
        {
            shared.sort_draws(ctx, &draws);
        }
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
            shared.draw_group(&mut pass, group, &scene_depth, layer.as_ref());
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
