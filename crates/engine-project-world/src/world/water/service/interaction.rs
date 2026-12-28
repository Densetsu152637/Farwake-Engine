//! The tick of ripples, wakes and foam: floating bodies near a surface disturb its grid.
use super::super::component::BuoyancyComponent;
use super::{Body, Ground, Waters, local_ground};
use crate::simulation::physics::{self, PhysicsBody3D, Shape};
use bevy_ecs::prelude::*;
use engine_water::InteractionField;
use glam::{Vec2, Vec3};
use std::sync::Arc;

/// A body that can leave a wake: world position and velocity, horizontal radius.
struct Mover {
    position: Vec3,
    velocity: Vec3,
    radius: f32,
}

fn movers(world: &mut World) -> Vec<Mover> {
    let entities: Vec<Entity> = crate::walk::with::<BuoyancyComponent>(world)
        .filter(|e| e.contains::<BuoyancyComponent>())
        .map(|e| e.id())
        .collect();
    let mut out: Vec<(Entity, Mover)> = entities
        .into_iter()
        .filter_map(|entity| {
            let collider = world.get::<PhysicsBody3D>(entity)?;
            let radius = match collider.shape {
                Shape::Box => collider.half_extents[0].max(collider.half_extents[2]),
                Shape::Ball | Shape::Capsule | Shape::Cylinder => collider.radius,
                _ => 0.5,
            };
            let state = physics::body_state(world, entity).ok()?;
            Some((
                entity,
                Mover {
                    position: state.position,
                    velocity: state.linear_velocity,
                    radius,
                },
            ))
        })
        .collect();
    // A fixed order: overlapping disturbances add in the same order every run.
    out.sort_by_key(|(entity, _)| *entity);
    out.into_iter().map(|(_, m)| m).collect()
}

fn step_body(
    ground: &Ground,
    body: &Body,
    field: &mut InteractionField,
    movers: &[Mover],
    dt: f32,
) {
    let sampler = local_ground(ground, body);
    for mover in movers {
        let local = body.local_from_world.transform_point3(mover.position);
        let at = Vec2::new(local.x, local.z);
        let Some(surface) = body.surface.sample(at, &sampler) else {
            continue;
        };
        // Only a body that touches the surface disturbs it.
        if (local.y - surface.height).abs() > mover.radius + 0.5 {
            continue;
        }
        let velocity = body.local_from_world.transform_vector3(mover.velocity);
        field.move_body(at, Vec2::new(velocity.x, velocity.z), mover.radius, dt);
    }
    field.step(dt, |p| {
        body.surface
            .sample(p, &sampler)
            .map_or(0.0, |s| s.crest_foam)
    });
}

/// Advances the interaction grid of every water body that has one.
pub(super) fn step_interaction(world: &mut World, dt: f32) {
    let any = world
        .resource::<Waters>()
        .bodies
        .values()
        .any(|b| b.interaction.is_some());
    if !any {
        return;
    }
    let movers = movers(world);
    let mut waters = world.resource_mut::<Waters>();
    let waters = &mut *waters;
    for body in waters.bodies.values_mut() {
        let Some(mut field) = body.interaction.take() else {
            continue;
        };
        step_body(&waters.ground, body, Arc::make_mut(&mut field), &movers, dt);
        body.interaction = Some(field);
    }
}
