//! Select the same water for desktop media, status and the underwater pass.
//! A camera inside an exclusion sees air, but a ray can leave the hull and
//! travel through water before reaching its target.
use super::{
    EffectsUniform, FogUniform, SceneViews, Shared, body_bind_group, draw_body, effects_uniform,
    upload,
};
use crate::WorldRenderError;
use engine_core::Result;
use engine_project::world::water::{WaterEffectsSet, WaterRenderItem, WaterRenderSet};
use engine_render_pipeline::{DrawStats, FeatureContext};
use engine_water::{NoGround, Underwater, WaterEffects, WaterOptics, WaterSurface};
use glam::{Mat4, Vec2, Vec3};
use std::sync::Arc;

struct Medium<'a> {
    item: &'a WaterRenderItem,
    depth: f32,
    excluded: bool,
}

// Rank in world metres. An excluded body is useful only for rays leaving
// a dry volume when no other water actually contains the camera.
fn medium_at<'a>(
    set: &'a WaterRenderSet,
    effects: Option<&WaterEffectsSet>,
    camera: Vec3,
) -> Option<Medium<'a>> {
    let mut best: Option<Medium<'a>> = None;
    for item in &set.items {
        let world = Mat4::from_cols_array_2d(&item.world_from_local);
        let mut local = world.inverse().transform_point3(camera);
        let at = Vec2::new(local.x, local.z);
        let Some(sample) = item.surface.sample(at, &NoGround) else {
            continue;
        };
        let own = effects.and_then(|e| e.bodies.get(&item.id));
        let excluded = own.is_some_and(|e| e.excludes(local));
        local.y = sample.height;
        if let Some(field) = own.and_then(|e| e.interaction.as_ref()) {
            local.y += field.sample(at).height;
        }
        let depth = world.transform_point3(local).y - camera.y;
        if depth > 0.0
            && best.as_ref().is_none_or(|other| {
                (!excluded && other.excluded) || (excluded == other.excluded && depth > other.depth)
            })
        {
            best = Some(Medium {
                item,
                depth,
                excluded,
            });
        }
    }
    best
}

/// Camera immersion for a render set with no interactive heights or exclusions.
/// For a world with effects use [`camera_underwater_with_effects`].
#[must_use]
pub fn camera_underwater(
    set: &WaterRenderSet,
    camera: Vec3,
) -> Option<(String, Underwater, Arc<WaterSurface>)> {
    camera_underwater_with_effects(set, None, camera)
}

/// Highest water surface containing the camera, after displacement and exclusions.
/// Depth and absorption use metres in the rendered world.
#[must_use]
pub fn camera_underwater_with_effects(
    set: &WaterRenderSet,
    effects: Option<&WaterEffectsSet>,
    camera: Vec3,
) -> Option<(String, Underwater, Arc<WaterSurface>)> {
    let Medium { item, depth, .. } = medium_at(set, effects, camera).filter(|m| !m.excluded)?;
    let optics = &item.surface.optics;
    let under = Underwater {
        depth,
        fog_color: optics.fog_color,
        fog_density: optics.fog_density,
        transmittance: optics.transmittance(depth),
    };
    Some((item.id.clone(), under, item.surface.clone()))
}

impl Shared {
    pub(crate) fn draw_underwater(
        &mut self,
        ctx: &mut FeatureContext<'_>,
    ) -> Result<Option<String>> {
        self.prepared(crate::names::WATER_UNDERWATER)?;
        let Some(set) = self.live_set(ctx) else {
            return Ok(None);
        };
        let all = ctx.world.and_then(|w| w.get_resource::<WaterEffectsSet>());
        let Some(medium) = medium_at(set, all, ctx.view.camera_position()) else {
            return Ok(None);
        };
        let item = medium.item;
        let none = WaterEffects::default();
        let own = all
            .and_then(|e| e.bodies.get(&item.id))
            .map_or(&none, |e| e.as_ref());
        let effects = effects_uniform(item, own);
        let (color, depth) = self.copy_scene(ctx)?;
        if !own.exclusions.is_empty()
            || ctx.view.features.get(crate::names::WATER) == Some(false)
            || !self.bodies.contains_key(&item.id)
        {
            self.cap_water_depth(ctx, item, own, &depth)?;
        }
        self.apply_fog(ctx, &item.surface.optics, &effects, &color, &depth)?;
        Ok((!medium.excluded).then(|| item.id.clone()))
    }

    // Draw the displaced surface without its exclusion holes into a *private*
    // depth copy. A nearer wall still wins. The subsequent ray integral stops
    // at the true water exit, then removes the dry intervals along that ray.
    fn cap_water_depth(
        &mut self,
        ctx: &mut FeatureContext<'_>,
        item: &WaterRenderItem,
        own: &WaterEffects,
        depth: &wgpu::TextureView,
    ) -> Result<()> {
        if ctx.view.features.get(crate::names::WATER) == Some(false)
            || !self.bodies.contains_key(&item.id)
        {
            self.sync_body(ctx.gpu, item)?;
            if let Some(body) = self.bodies.get_mut(&item.id) {
                let u = effects_uniform(item, own);
                ctx.gpu
                    .queue
                    .write_buffer(&body.effects, 0, bytemuck::bytes_of(&u));
                upload::sync_interaction(ctx.gpu, body, own);
            }
        }
        let prepared = self.prepared(crate::names::WATER_UNDERWATER)?;
        let body = self
            .bodies
            .get(&item.id)
            .ok_or_else(|| WorldRenderError::not_prepared(crate::names::WATER))?;
        let blank = prepared.blank_color.create_view(&Default::default());
        let blank_depth = prepared.blank_depth.create_view(&Default::default());
        let scene = SceneViews {
            color: &blank,
            depth: &blank_depth,
            submerged: &blank,
        };
        let label = "world.water underwater ray limit";
        let group = body_bind_group(ctx.gpu, prepared, body, &scene, label);
        let mut pass = ctx.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&prepared.uncut_depth);
        pass.set_bind_group(0, ctx.view_bind_group, &[]);
        draw_body(&mut pass, &group, &body.mesh);
        drop(pass);
        ctx.record_draws(DrawStats {
            draw_calls: 1,
            instances: 1,
        });
        Ok(())
    }

    fn apply_fog(
        &self,
        ctx: &mut FeatureContext<'_>,
        optics: &WaterOptics,
        effects: &EffectsUniform,
        color_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
    ) -> Result<()> {
        let prepared = self.prepared(crate::names::WATER_UNDERWATER)?;
        let fog = FogUniform {
            color_density: [
                optics.fog_color[0],
                optics.fog_color[1],
                optics.fog_color[2],
                optics.fog_density,
            ],
            absorption: [
                optics.absorption[0],
                optics.absorption[1],
                optics.absorption[2],
                0.0,
            ],
        };
        ctx.gpu
            .queue
            .write_buffer(&prepared.fog_uniform, 0, bytemuck::bytes_of(&fog));
        ctx.gpu
            .queue
            .write_buffer(&prepared.fog_effects, 0, bytemuck::bytes_of(effects));
        let group = ctx
            .gpu
            .device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("world.water.underwater"),
                layout: &prepared.fog_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: prepared.fog_uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(color_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(depth_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: prepared.fog_effects.as_entire_binding(),
                    },
                ],
            });
        let hdr = ctx.scene_color()?.view.clone();
        let view_group = ctx.view_bind_group;
        let mut pass = ctx.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("world.water.underwater"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &hdr,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&prepared.underwater);
        pass.set_bind_group(0, view_group, &[]);
        pass.set_bind_group(1, &group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        Ok(())
    }
}
