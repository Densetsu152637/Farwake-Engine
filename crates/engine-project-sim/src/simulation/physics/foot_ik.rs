//! Ground traces for animation foot placement. The animation stage runs while the physics
//! resource is out of the world, so the simulation hands the physics service to the graph
//! players, which cast their rays through it in the same update.
use super::{Physics, body_id, mapped};
use crate::Result;
use bevy_ecs::prelude::*;
use engine_physics::dim3;
use glam::Vec3;

impl Physics {
    /// The point and normal where a world-space ray first hits a 3D collider, as of the
    /// last synchronization. Sensors and the bodies of `exclude` are passed through.
    pub(in crate::simulation) fn ground_ray(
        &self,
        origin: Vec3,
        direction: Vec3,
        length: f32,
        exclude: &[Entity],
    ) -> Result<Option<(Vec3, Vec3)>> {
        let filter = dim3::QueryFilter {
            mask: u32::MAX,
            // A query filter takes at most 1024 bodies.
            exclude: exclude.iter().take(1024).map(|e| body_id(*e)).collect(),
            sensors: dim3::SensorFilter::Exclude,
            kinds: dim3::KindFilter {
                fixed: true,
                dynamic: true,
                kinematic: true,
            },
        };
        Ok(self
            .worlds
            .three
            .raycast_hit(origin.to_array(), direction.to_array(), length, &filter)
            .map_err(mapped)?
            .map(|hit| (Vec3::from(hit.point), Vec3::from(hit.normal))))
    }
}
