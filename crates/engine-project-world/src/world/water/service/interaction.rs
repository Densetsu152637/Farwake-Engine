//! The tick of ripples, wakes and foam: floating bodies near a surface disturb its grid.
use super::super::component::BuoyancyComponent;
use super::{Body, Ground, Waters, local_ground};
use crate::simulation::physics::{self, PhysicsBody3D, Shape};
use bevy_ecs::prelude::*;
use engine_water::InteractionField;
use glam::{Mat3, Mat4, Vec2, Vec3};
use std::sync::Arc;

/// Simulated pose and motion, with the collider's authored dimensions.
struct Mover<'a> {
    entity: Entity,
    position: Vec3,
    velocity: Vec3,
    world_from_collider: Mat3,
    collider: &'a PhysicsBody3D,
}

/// Project each primitive onto the water axes. The columns are the collider's
/// scaled local axes expressed in the water frame.
fn half_extents(collider: &PhysicsBody3D, water_from_collider: Mat3) -> Vec3 {
    let x = water_from_collider.x_axis;
    let y = water_from_collider.y_axis;
    let z = water_from_collider.z_axis;
    let ball = || (x * x + y * y + z * z).sqrt() * collider.radius;
    match collider.shape {
        Shape::Box => water_from_collider.abs() * Vec3::from(collider.half_extents),
        Shape::Ball => ball(),
        Shape::Capsule => y.abs() * collider.half_height + ball(),
        Shape::Cylinder => {
            y.abs() * collider.half_height + (x * x + z * z).sqrt() * collider.radius
        }
        // Shapes with custom buoyancy samples keep their previous wake approximation.
        Shape::ConvexHull | Shape::Compound | Shape::TriMesh | Shape::HeightField => {
            Vec3::new(0.5, 1.0, 0.5)
        }
    }
}

fn collider_scale(world: &World, entity: Entity) -> Option<Vec3> {
    if world.get::<crate::Parent>(entity).is_none() {
        return Some(Vec3::from(world.get::<crate::Transform>(entity)?.scale).abs());
    }
    let matrix = crate::world_transform(world, entity).ok()?.matrix;
    let basis = Mat3::from_mat4(Mat4::from_cols_array_2d(&matrix));
    Some(Vec3::new(
        basis.x_axis.length(),
        basis.y_axis.length(),
        basis.z_axis.length(),
    ))
}

fn movers(world: &World) -> Vec<Mover<'_>> {
    let mut out: Vec<_> = crate::walk::with_both::<BuoyancyComponent, PhysicsBody3D>(world)
        .filter_map(|e| {
            let entity = e.id();
            let collider = world.get::<PhysicsBody3D>(entity)?;
            let state = physics::body_state(world, entity).ok()?;
            let scale = collider_scale(world, entity)?;
            Some(Mover {
                entity,
                position: state.position,
                velocity: state.linear_velocity,
                world_from_collider: Mat3::from_quat(state.rotation) * Mat3::from_diagonal(scale),
                collider,
            })
        })
        .collect();
    // A fixed order: overlapping disturbances add in the same order every run.
    out.sort_by_key(|m| m.entity);
    out
}

fn step_body(
    ground: &Ground,
    body: &Body,
    field: &mut InteractionField,
    movers: &[Mover<'_>],
    dt: f32,
) {
    let sampler = local_ground(ground, body);
    let water_from_world = Mat3::from_mat4(body.local_from_world);
    for mover in movers {
        let local = body.local_from_world.transform_point3(mover.position);
        let at = Vec2::new(local.x, local.z);
        let Some(surface) = body.surface.sample(at, &sampler) else {
            continue;
        };
        let half = half_extents(mover.collider, water_from_world * mover.world_from_collider);
        if (local.y - surface.height).abs() > half.y {
            continue;
        }
        let velocity = body.local_from_world.transform_vector3(mover.velocity);
        let radius = half.x.max(half.z);
        field.move_body(at, Vec2::new(velocity.x, velocity.z), radius, dt);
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
    world.resource_scope(|world, mut waters: Mut<Waters>| {
        let movers = movers(world);
        let waters = &mut *waters;
        for body in waters.bodies.values_mut() {
            let Some(mut field) = body.interaction.take() else {
                continue;
            };
            step_body(&waters.ground, body, Arc::make_mut(&mut field), &movers, dt);
            body.interaction = Some(field);
        }
    });
}
