//! Ground traces for animation foot placement. The animation stage runs while the physics
//! service is out of the world, so it leaves its rays in [`GroundTraces`]; this feature
//! casts them at the next physics synchronization of the same update and the graph player
//! reads the hits in its following update.
use super::{Context, Feature, body_id, mapped};
use crate::Result;
use bevy_ecs::prelude::*;
use engine_physics::dim3;
use glam::Vec3;
use std::{collections::BTreeMap, sync::Mutex};

/// One world-space ray and, once cast, the point and normal it hit.
#[derive(Clone, Copy, Debug)]
pub(in crate::simulation) struct Trace {
    pub origin: Vec3,
    pub direction: Vec3,
    pub length: f32,
    pub hit: Option<(Vec3, Vec3)>,
}
/// The rays of one graph player and the entities they pass through.
#[derive(Debug, Default)]
pub(in crate::simulation) struct PlayerTraces {
    pub exclude: Vec<Entity>,
    pub traces: Vec<Trace>,
}
/// Traces by graph player owner.
#[derive(Resource, Default)]
pub(in crate::simulation) struct GroundTraces(pub Mutex<BTreeMap<Entity, PlayerTraces>>);

pub(super) struct FootTraces;
impl Feature for FootTraces {
    fn name(&self) -> &'static str {
        "foot_ik"
    }
    fn sync(&mut self, cx: Context<'_>, world: &World) -> Result<()> {
        let Some(resource) = world.get_resource::<GroundTraces>() else {
            return Ok(());
        };
        let mut players = resource
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for player in players.values_mut() {
            let filter = dim3::QueryFilter {
                mask: u32::MAX,
                // A query filter takes at most 1024 bodies.
                exclude: player
                    .exclude
                    .iter()
                    .take(1024)
                    .map(|e| body_id(*e))
                    .collect(),
                sensors: dim3::SensorFilter::Exclude,
                kinds: dim3::KindFilter {
                    fixed: true,
                    dynamic: true,
                    kinematic: true,
                },
            };
            for trace in &mut player.traces {
                trace.hit = cx
                    .worlds
                    .three
                    .raycast_hit(
                        trace.origin.to_array(),
                        trace.direction.to_array(),
                        trace.length,
                        &filter,
                    )
                    .map_err(mapped)?
                    .map(|hit| (Vec3::from(hit.point), Vec3::from(hit.normal)));
            }
        }
        Ok(())
    }
}
