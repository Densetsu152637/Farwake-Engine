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
        // A large rig may bind thousands of transforms and only one collider. Only
        // distinct live bodies count against the physics filter's exclusion limit.
        let mut exclude: Vec<_> = exclude
            .iter()
            .map(|e| body_id(*e))
            .filter(|id| self.worlds.three.contains(*id))
            .collect();
        exclude.sort_unstable();
        exclude.dedup();
        let filter = dim3::QueryFilter {
            mask: u32::MAX,
            exclude,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn add_body(physics: &mut Physics, entity: Entity) {
        physics
            .worlds
            .three
            .insert(
                body_id(entity),
                dim3::BodyDesc::default(),
                dim3::Shape::Ball { radius: 0.5 },
                engine_physics::Material::default(),
            )
            .unwrap();
    }

    #[test]
    fn foot_trace_excludes_a_body_after_many_transform_only_joints() {
        let mut world = World::new();
        let mut physics = Physics::new(Default::default()).unwrap();
        let targets: Vec<_> = (0..=dim3::MAX_QUERY_EXCLUDES)
            .map(|_| world.spawn_empty().id())
            .collect();
        add_body(&mut physics, targets[dim3::MAX_QUERY_EXCLUDES]);
        let cast = |exclude: &[Entity]| physics.ground_ray(Vec3::Y, -Vec3::Y, 2., exclude).unwrap();
        assert!(cast(&[]).is_some());
        assert!(cast(&targets).is_none());
    }

    #[test]
    fn foot_trace_rejects_too_many_distinct_body_exclusions() {
        let mut world = World::new();
        let mut physics = Physics::new(Default::default()).unwrap();
        let mut targets = Vec::new();
        for _ in 0..=dim3::MAX_QUERY_EXCLUDES {
            let entity = world.spawn_empty().id();
            add_body(&mut physics, entity);
            targets.push(entity);
        }
        let error = physics
            .ground_ray(Vec3::Y, -Vec3::Y, 2., &targets)
            .unwrap_err();
        assert_eq!(error.diagnostics[0].code, "simulation.invalid");
        assert!(error.to_string().contains("1024"));
    }
}
