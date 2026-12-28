//! Dynamic bodies disturb the highest eligible surface. Foam uses the same grid.
use super::super::component::{BuoyancyComponent, WaterBodyComponent, WaterKind, WaveModel};
use super::candidates::{Candidate, Physical};
use super::{Body, Ground, Waters, local_ground};
use crate::{Error, Result};
use bevy_ecs::prelude::*;
use engine_water::InteractionField;
use glam::{Mat3, Vec2, Vec3};

/// Per active river per tick: a full 256 x 256 grid against 64 centreline segments.
const MAX_RIVER_FOAM_CHECKS: u64 = 4_194_304;

/// Determine once at rebuild whether crest sampling is needed and can fit the budget.
/// Called after the component's field limits and river point count have been validated.
pub(super) fn sample_crests(component: &WaterBodyComponent) -> Result<bool> {
    let grid = &component.interaction;
    if !grid.enabled || grid.breaking_foam == 0.0 {
        return Ok(false);
    }
    // A wave without horizontal displacement has unit Jacobian, so cannot break.
    let waves = &component.waves;
    let active = match waves.model {
        WaveModel::None => false,
        // Valid Gerstner sets have a strictly positive determinant. A choppy FFT
        // can fold, which produces full crest foam even at a zero threshold.
        WaveModel::Gerstner => {
            component.optics.foam_threshold > 0.0
                && waves
                    .gerstner
                    .iter()
                    .any(|w| w.amplitude > 0.0 && w.steepness > 0.0)
        }
        WaveModel::Fft => waves.fft.choppiness > 0.0 && waves.fft.amplitude > 0.0,
    };
    if active && component.kind == WaterKind::River {
        let river = &component.river;
        let segments = (river.points.len() - 1) as u64 * u64::from(river.subdivisions);
        let checks = u64::from(grid.resolution).pow(2) * segments;
        if checks > MAX_RIVER_FOAM_CHECKS {
            return Err(Error::new(
                "water.interaction.river_foam_budget",
                format!(
                    "river breaking foam needs {checks} segment checks per tick, limit {MAX_RIVER_FOAM_CHECKS}. Reduce interaction resolution or river subdivisions"
                ),
            ));
        }
    }
    Ok(active)
}

struct Contact {
    water: Entity,
    world_height: f32,
    at: Vec2,
    radius: f32,
}

/// Choose in world space, but measure contact and test dry volumes in each
/// water's own frame. Completed wakes must not feed back into their own source.
fn contact(waters: &Waters, physical: Physical, only: &str, owner: &str) -> Option<Contact> {
    let world_from_body = Mat3::from_quat(physical.state.rotation);
    let mut best: Option<Contact> = None;
    for (&water, body) in &waters.bodies {
        if !only.is_empty() && only != body.id {
            continue;
        }
        let local = body
            .local_from_world
            .transform_point3(physical.state.position);
        let at = Vec2::new(local.x, local.z);
        let sampler = local_ground(&waters.ground, body);
        let Some(surface) = body.surface.sample(at, &sampler) else {
            continue;
        };
        let touch = Vec3::new(local.x, surface.height, local.z);
        if body.excluded(touch, Some(owner)) {
            continue;
        }
        // A higher lake beyond the collider cannot mask a lower contact.
        let water_from_body = Mat3::from_mat4(body.local_from_world) * world_from_body;
        let half = physical.collider.half_extents(water_from_body);
        if (local.y - surface.height).abs() > half.y {
            continue;
        }
        let world_height = body.world_from_local.transform_point3(touch).y;
        if best.as_ref().is_none_or(|b| world_height > b.world_height) {
            best = Some(Contact {
                water,
                world_height,
                at,
                radius: half.x.max(half.z),
            });
        }
    }
    best
}

fn wake(world: &World, waters: &mut Waters, candidate: &Candidate, dt: f32) {
    let Ok(physical) = candidate.physical else {
        return;
    };
    let state = physical.state;
    if state.linear_velocity == Vec3::ZERO {
        return;
    }
    let Some(buoyancy) = world.get::<BuoyancyComponent>(candidate.entity) else {
        return;
    };
    let Some(contact) = contact(waters, physical, &buoyancy.water, &candidate.id) else {
        return;
    };
    let Some(body) = waters.bodies.get_mut(&contact.water) else {
        return;
    };
    let Some(field) = &mut body.interaction else {
        return;
    };
    let velocity = body
        .local_from_world
        .transform_vector3(state.linear_velocity);
    field.move_body(
        contact.at,
        Vec2::new(velocity.x, velocity.z),
        contact.radius,
        dt,
    );
}

fn step_grid(ground: &Ground, body: &Body, field: &mut InteractionField, dt: f32) {
    if !body.sample_crests {
        field.step(dt, |_| 0.0);
        return;
    }
    let sampler = local_ground(ground, body);
    field.step(dt, |p| {
        body.surface
            .sample(p, &sampler)
            .map_or(0.0, |s| s.crest_foam)
    });
}

/// Advances each interaction grid after applying the admitted bodies in authored order.
pub(super) fn step_interaction(world: &mut World, candidates: &[Candidate], dt: f32) {
    if !world
        .resource::<Waters>()
        .bodies
        .values()
        .any(|b| b.interaction.is_some())
    {
        return;
    }
    world.resource_scope(|world, mut waters: Mut<Waters>| {
        let waters = &mut *waters;
        for candidate in candidates {
            wake(world, waters, candidate, dt);
        }
        for body in waters.bodies.values_mut() {
            let Some(mut field) = body.interaction.take() else {
                continue;
            };
            step_grid(&waters.ground, body, &mut field, dt);
            body.interaction = Some(field);
        }
    });
}
