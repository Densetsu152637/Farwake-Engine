//! Exclusion volumes against the water queries.
use super::super::component::{WaterBodyComponent, WaterExclusion, WaterKind, WaveModel};
use super::query::{query_water, water_at};
use super::{WaterClock, Waters, install, step_water};
use crate::Transform;
use crate::runtime::AuthoredId;
use bevy_ecs::prelude::*;
use engine_water::Deformer;
use glam::Vec3;

fn id(name: &str) -> AuthoredId {
    AuthoredId {
        id: name.into(),
        name: name.into(),
    }
}

fn lake(exclusions: Vec<WaterExclusion>) -> WaterBodyComponent {
    let mut body = WaterBodyComponent {
        kind: WaterKind::Lake,
        half_extent: [50.0, 50.0],
        exclusions,
        ..WaterBodyComponent::default()
    };
    body.waves.model = WaveModel::None;
    body
}

/// An authored deformer raises the height queries and buoyancy read; without interaction
/// the surface is unchanged.
#[test]
fn queries_see_deformers_only_when_interaction_is_enabled() {
    let height = |enabled: bool| {
        let mut world = World::new();
        install(&mut world);
        let mut body = lake(Vec::new());
        body.interaction.enabled = enabled;
        body.interaction.deformers = vec![Deformer {
            amplitude: 0.4,
            half_extent: [4.0, 4.0],
            ..Deformer::default()
        }];
        world.spawn((id("lake"), Transform::default(), body));
        step_water(&mut world, 1.0 / 60.0).unwrap();
        water_at(&world, Vec3::new(0.0, -1.0, 0.0))
            .unwrap()
            .surface_height
    };
    assert!(height(true) > 0.3);
    assert_eq!(height(false), 0.0);
}

/// Sampled water height reports no water inside a static volume, and the volume's owner
/// ignores its own volume so it still floats.
#[test]
fn queries_report_no_water_inside_an_exclusion_volume() {
    let mut world = World::new();
    install(&mut world);
    let cave = WaterExclusion {
        center: [10.0, -2.0, 0.0],
        half_extent: [2.0, 2.0, 2.0],
        ..WaterExclusion::default()
    };
    world.spawn((id("lake"), Transform::default(), lake(vec![cave])));
    step_water(&mut world, 1.0 / 60.0).unwrap();
    assert!(water_at(&world, Vec3::new(10.0, -1.0, 0.0)).is_none());
    let outside = water_at(&world, Vec3::new(0.0, -1.0, 0.0)).unwrap();
    assert!(outside.surface_height.abs() < 1.0e-5);
    assert!(world.contains_resource::<Waters>() && world.contains_resource::<WaterClock>());
    let own = query_water(&world, Vec3::new(10.0, -1.0, 0.0), None, Some(""));
    assert!(own.is_some(), "ignoring the volume's owner");
}
