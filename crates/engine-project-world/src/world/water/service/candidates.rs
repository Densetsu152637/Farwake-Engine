//! One admission pass and one physical pose for wake contact and buoyancy.
use super::super::component::BuoyancyComponent;
use super::{MAX_BUOYANT_BODIES, authored_id};
use crate::simulation::physics::{self, BodyState, Motion, PhysicsBody3D, Shape};
use bevy_ecs::prelude::{Entity, World};
use glam::{Mat3, Mat4, Vec3};
use std::f32::consts::PI;

/// A buoyancy status is produced even when the admitted entity cannot float.
pub(super) struct Candidate {
    pub entity: Entity,
    pub id: String,
    pub physical: Result<Physical, &'static str>,
}

#[derive(Clone, Copy)]
pub(super) struct Physical {
    pub state: BodyState,
    pub collider: Collider,
}

/// Primitive dimensions in metres, scaled like the physics backend.
#[derive(Clone, Copy)]
pub(super) enum Collider {
    Box(Vec3),
    Ball(f32),
    Capsule { radius: f32, half_height: f32 },
    Cylinder { radius: f32, half_height: f32 },
    Custom,
}

impl Collider {
    fn scaled(body: &PhysicsBody3D, scale: Vec3) -> Self {
        let radius = body.radius * scale.x;
        let half_height = body.half_height * scale.y;
        match body.shape {
            Shape::Box => Self::Box(Vec3::from(body.half_extents) * scale),
            Shape::Ball => Self::Ball(radius),
            Shape::Capsule => Self::Capsule {
                radius,
                half_height,
            },
            Shape::Cylinder => Self::Cylinder {
                radius,
                half_height,
            },
            Shape::ConvexHull | Shape::Compound | Shape::TriMesh | Shape::HeightField => {
                Self::Custom
            }
        }
    }

    /// Body-local half sizes and displaced volume for the automatic sample lattice.
    pub fn bounds(self) -> Option<(Vec3, f32)> {
        let ball = |r: f32| 4.0 / 3.0 * PI * r.powi(3);
        let barrel = |r: f32, h: f32| PI * r.powi(2) * 2.0 * h;
        match self {
            Self::Box(half) => Some((half, 8.0 * half.element_product())),
            Self::Ball(radius) => Some((Vec3::splat(radius), ball(radius))),
            Self::Capsule {
                radius,
                half_height,
            } => Some((
                Vec3::new(radius, half_height + radius, radius),
                barrel(radius, half_height) + ball(radius),
            )),
            Self::Cylinder {
                radius,
                half_height,
            } => Some((
                Vec3::new(radius, half_height, radius),
                barrel(radius, half_height),
            )),
            Self::Custom => None,
        }
    }

    /// Water-local support of each primitive. The columns are the body's rotated
    /// axes in the water frame. Scale is already included in the dimensions.
    pub fn half_extents(self, water_from_body: Mat3) -> Vec3 {
        let x = water_from_body.x_axis;
        let y = water_from_body.y_axis;
        let z = water_from_body.z_axis;
        let ball = |radius: f32| (x * x + y * y + z * z).sqrt() * radius;
        match self {
            Self::Box(half) => water_from_body.abs() * half,
            Self::Ball(radius) => ball(radius),
            Self::Capsule {
                radius,
                half_height,
            } => y.abs() * half_height + ball(radius),
            Self::Cylinder {
                radius,
                half_height,
            } => y.abs() * half_height + (x * x + z * z).sqrt() * radius,
            // Custom buoyancy samples have no primitive bounds. Preserve the wake approximation.
            Self::Custom => Vec3::new(0.5, 1.0, 0.5),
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

fn physical(world: &World, entity: Entity) -> Result<Physical, &'static str> {
    let body = world
        .get::<PhysicsBody3D>(entity)
        .ok_or("engine.Buoyancy needs an engine.PhysicsBody3D")?;
    if body.motion != Motion::Dynamic {
        return Err("only dynamic bodies float");
    }
    let state =
        physics::body_state(world, entity).map_err(|_| "the physics body is not synced yet")?;
    let scale = collider_scale(world, entity).ok_or("the collider has no valid transform")?;
    Ok(Physical {
        state,
        collider: Collider::scaled(body, scale),
    })
}

/// The cap and order are shared. Resolve simulation state only for admitted dynamic bodies.
pub(super) fn candidates(world: &World) -> Vec<Candidate> {
    let mut bodies = crate::walk::with::<BuoyancyComponent>(world)
        .map(|e| (authored_id(world, e.id()), e.id()))
        .collect::<Vec<_>>();
    bodies.sort_unstable();
    bodies
        .into_iter()
        .take(MAX_BUOYANT_BODIES)
        .map(|(id, entity)| Candidate {
            id,
            entity,
            physical: physical(world, entity),
        })
        .collect()
}
