//! Water queries, surface interactions and render path diagnostics.
use super::super::component::{
    BuoyancyComponent, WaterBodyComponent, WaterExclusion, WaterKind, WaterRenderMode, WaveModel,
};
use super::query::{buoyancy_status, query_water, status, water_at};
use super::{
    WaterClock, WaterEffectsSet, WaterGpuRenderer, Waters, install, step_water, update_water_render,
};
use crate::Transform;
use crate::runtime::{AuthoredId, EntityLookup};
use crate::simulation::physics::Shape;
use crate::simulation::{PhysicsBody3D, SimulationConfig};
use bevy_ecs::prelude::*;
use engine_water::{Deformer, FoamSource, GerstnerWave};
use glam::{Quat, Vec3};

mod hydrology;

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
/// ignores the volume that follows it, not the static one.
#[test]
fn queries_report_no_water_inside_an_exclusion_volume() {
    let mut world = World::new();
    install(&mut world);
    let cave = WaterExclusion {
        center: [10.0, -2.0, 0.0],
        half_extent: [2.0, 2.0, 2.0],
        ..WaterExclusion::default()
    };
    let hold = WaterExclusion {
        follow: "hull".into(),
        half_extent: [2.0, 2.0, 2.0],
        ..WaterExclusion::default()
    };
    spawn_followed(&mut world, "hull", Vec3::new(-10.0, 0.0, 0.0));
    world.spawn((id("lake"), Transform::default(), lake(vec![cave, hold])));
    step_water(&mut world, 1.0 / 60.0).unwrap();
    assert!(water_at(&world, Vec3::new(10.0, -1.0, 0.0)).is_none());
    let outside = water_at(&world, Vec3::new(0.0, -1.0, 0.0)).unwrap();
    assert!(outside.surface_height.abs() < 1.0e-5);
    assert!(world.contains_resource::<Waters>() && world.contains_resource::<WaterClock>());
    let held = Vec3::new(-10.0, -1.0, 0.0);
    assert!(water_at(&world, held).is_none());
    let own = query_water(&world, held, None, Some("hull"));
    assert!(own.is_some(), "the hull ignores the volume following it");
    let caved = query_water(&world, Vec3::new(10.0, -1.0, 0.0), None, Some("hull"));
    assert!(
        caved.is_none(),
        "the hull does not ignore the static volume"
    );
}

/// An entity exclusion volumes can follow, registered in the entity lookup.
fn spawn_followed(world: &mut World, name: &str, position: Vec3) -> Entity {
    let transform = Transform {
        position: position.to_array(),
        ..Transform::default()
    };
    let entity = world.spawn((id(name), transform)).id();
    world
        .get_resource_or_insert_with(EntityLookup::default)
        .0
        .insert(name.into(), entity);
    entity
}

/// A world with water and the physics of the floating bodies.
fn physics_world() -> World {
    let mut world = World::new();
    install(&mut world);
    crate::simulation::install(&mut world, Some(SimulationConfig::default())).unwrap();
    world
}

/// A dynamic 1 m box of density 0.5 that floats.
fn floating_box(velocity: [f32; 3]) -> (PhysicsBody3D, BuoyancyComponent) {
    let mut body = PhysicsBody3D {
        velocity,
        ..PhysicsBody3D::default()
    };
    body.material.density = 0.5;
    (body, BuoyancyComponent::default())
}

/// One runtime tick of the water service and then physics.
fn tick(world: &mut World) {
    step_water(world, 1.0 / 60.0).unwrap();
    crate::simulation::step(world, 1.0 / 60.0).unwrap();
}

/// One tick on flat, still water before buoyancy can change the body's motion.
fn first_wake(body: PhysicsBody3D, height: f32, rotation: Quat, scale: [f32; 3]) -> Vec<f32> {
    let mut world = physics_world();
    let mut pond = lake(Vec::new());
    pond.interaction.enabled = true;
    pond.interaction.size = [16.0; 2];
    pond.interaction.resolution = 64;
    let surface = Transform {
        position: [0.0, 8.0, 0.0],
        ..Transform::default()
    };
    let pose = Transform {
        position: [0.0, surface.position[1] + height, 0.0],
        rotation: rotation.to_array(),
        scale,
        ..Transform::default()
    };
    let moving = PhysicsBody3D {
        velocity: [3.0, 0.0, 0.0],
        ..body
    };
    world.spawn((id("hull"), pose, moving, BuoyancyComponent::default()));
    let water = world.spawn((id("pond"), surface, pond)).id();
    crate::simulation::prepare(&mut world).unwrap();
    step_water(&mut world, 1.0 / 60.0).unwrap();
    world.resource::<Waters>().bodies[&water]
        .interaction
        .as_ref()
        .unwrap()
        .texels()
        .iter()
        .map(|texel| texel[0])
        .collect()
}

#[test]
fn a_deep_spar_raises_the_same_narrow_wake_as_a_short_box_at_the_surface() {
    let spar = PhysicsBody3D {
        half_extents: [0.5, 4.0, 0.5],
        ..PhysicsBody3D::default()
    };
    let upright = |body, height| first_wake(body, height, Quat::IDENTITY, [1.0; 3]);
    let reference = upright(PhysicsBody3D::default(), 0.0);
    assert!(reference.iter().any(|&h| h > 0.0));
    assert!(reference.iter().any(|&h| h < 0.0));
    assert!(upright(spar, -2.0) == reference, "wake footprint changed");
}

#[test]
fn surface_contact_uses_the_rotated_and_scaled_box_height() {
    let flat = PhysicsBody3D {
        half_extents: [4.0, 0.25, 0.5],
        ..PhysicsBody3D::default()
    };
    let turned = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    for (height, rotation, scale, touches) in [
        (0.375, Quat::IDENTITY, [1.0; 3], false),
        (-2.0, Quat::IDENTITY, [1.0; 3], false),
        (-2.0, turned, [1.0; 3], true),
        (-2.0, turned, [0.25, 1.0, 1.0], false),
        (1.5, Quat::IDENTITY, [1.0, 8.0, 1.0], true),
    ] {
        let wake = first_wake(flat.clone(), height, rotation, scale);
        assert_eq!(
            wake.iter().any(|&h| h != 0.0),
            touches,
            "height {height}, rotation {rotation:?}, scale {scale:?}"
        );
    }
}

#[test]
fn surface_contact_includes_a_box_grazing_the_surface_with_inherited_scale() {
    let forward_height = |height| {
        let mut world = physics_world();
        let parent = spawn_followed(&mut world, "frame", Vec3::new(0.0, height, 0.0));
        world.get_mut::<Transform>(parent).unwrap().scale = [1.0, 4.0, 1.0];
        world.spawn((
            id("boat"),
            Transform::default(),
            crate::Parent("frame".into()),
            floating_box([3.0, 0.0, 0.0]),
        ));
        let mut pond = lake(Vec::new());
        pond.interaction.enabled = true;
        pond.interaction.size = [16.0; 2];
        pond.interaction.resolution = 64;
        world.spawn((id("pond"), Transform::default(), pond));
        crate::simulation::prepare(&mut world).unwrap();
        step_water(&mut world, 1.0 / 60.0).unwrap();
        water_at(&world, Vec3::new(0.25, -1.0, 0.0))
            .unwrap()
            .surface_height
    };
    assert!(forward_height(-2.0) > 0.0);
    assert_eq!(forward_height(-2.125), 0.0);
}

#[test]
fn surface_contact_distinguishes_round_and_flat_caps() {
    // At 45 degrees the cylinder reaches 1.768 m, the capsule 1.914 m.
    let tilted = Quat::from_rotation_x(std::f32::consts::FRAC_PI_4);
    for (shape, height, rotation, scale, touches) in [
        (Shape::Capsule, -2.25, Quat::IDENTITY, 1.0, true),
        (Shape::Cylinder, -2.25, Quat::IDENTITY, 1.0, false),
        (Shape::Cylinder, 1.75, Quat::IDENTITY, 1.0, true),
        (Shape::Capsule, 1.85, tilted, 1.0, true),
        (Shape::Cylinder, 1.85, tilted, 1.0, false),
        (Shape::Ball, 1.25, tilted, 3.0, true),
        (Shape::Ball, 0.75, tilted, 1.0, false),
    ] {
        let collider = PhysicsBody3D {
            shape,
            half_height: 2.0,
            radius: 0.5,
            ..PhysicsBody3D::default()
        };
        let wake = first_wake(collider, height, rotation, [scale; 3]);
        assert_eq!(
            wake.iter().any(|&h| h != 0.0),
            touches,
            "{shape:?} at {height}, rotation {rotation:?}, scale {scale}"
        );
    }
}

fn check_cpu_diagnostic(mut water: WaterBodyComponent, effect: &str) {
    let mut world = World::new();
    install(&mut world);
    let ocean = spawn_followed(&mut world, "ocean", Vec3::ZERO);
    water.kind = WaterKind::Ocean;
    water.grid_resolution = 8;
    if water.render_mode == WaterRenderMode::Cpu {
        world.insert_resource(WaterGpuRenderer);
    }
    world.entity_mut(ocean).insert(water);
    step_water(&mut world, 1.0 / 60.0).unwrap();
    update_water_render(&mut world).unwrap();
    let cpu = status(&world, ocean).unwrap();
    assert_eq!(cpu.render_path, "cpu-mesh");
    let notes = cpu.notes.join(" ").to_ascii_lowercase();
    assert!(notes.contains("cpu") && notes.contains(effect), "{cpu:?}");

    world.insert_resource(WaterGpuRenderer);
    world
        .get_mut::<WaterBodyComponent>(ocean)
        .unwrap()
        .render_mode = WaterRenderMode::Auto;
    step_water(&mut world, 1.0 / 60.0).unwrap();
    update_water_render(&mut world).unwrap();
    let gpu = status(&world, ocean).unwrap();
    assert_eq!(gpu.render_path, "gpu-feature");
    assert!(gpu.notes.is_empty(), "{gpu:?}");
}

#[test]
fn cpu_mesh_reports_scattering_when_enabled_alone() {
    let mut water = lake(Vec::new());
    water.render_mode = WaterRenderMode::Cpu;
    water.scattering = 0.5;
    check_cpu_diagnostic(water, "scattering");
}

#[test]
fn auto_fallback_reports_lod_when_enabled_alone() {
    let mut water = lake(Vec::new());
    water.lod.enabled = true;
    check_cpu_diagnostic(water, "lod");
}

/// Buoyancy gives a body inside a static volume no water, while a hull floats although the
/// volume that follows it surrounds its sample points.
#[test]
fn buoyancy_reports_no_water_inside_an_exclusion_volume() {
    let mut world = physics_world();
    let cave = WaterExclusion {
        center: [10.0, 0.0, 0.0],
        half_extent: [2.0, 2.0, 2.0],
        ..WaterExclusion::default()
    };
    let hold = WaterExclusion {
        follow: "hull".into(),
        half_extent: [2.0, 2.0, 2.0],
        ..WaterExclusion::default()
    };
    let hull = spawn_followed(&mut world, "hull", Vec3::ZERO);
    world.entity_mut(hull).insert(floating_box([0.0; 3]));
    let cargo = spawn_followed(&mut world, "cargo", Vec3::new(10.0, 0.0, 0.0));
    world.entity_mut(cargo).insert(floating_box([0.0; 3]));
    world.spawn((id("lake"), Transform::default(), lake(vec![cave, hold])));
    crate::simulation::prepare(&mut world).unwrap();
    step_water(&mut world, 1.0 / 60.0).unwrap();
    let dry = buoyancy_status(&world, cargo).unwrap();
    assert_eq!(dry.points, 8, "{dry:?}");
    assert_eq!(dry.submerged_volume, 0.0, "{dry:?}");
    let afloat = buoyancy_status(&world, hull).unwrap();
    assert!(afloat.submerged_fraction > 0.4, "{afloat:?}");
}

/// Through the tick, a moving floating body raises a wake, a foam source and breaking crests
/// leave foam, and the effects are published for the renderer.
#[test]
fn a_floating_body_leaves_a_wake_through_the_tick() {
    let mut world = physics_world();
    world.insert_resource(WaterGpuRenderer);
    let mut pond = lake(Vec::new());
    pond.interaction.enabled = true;
    pond.interaction.size = [32.0, 32.0];
    pond.interaction.resolution = 64;
    pond.interaction.body_strength = 1.0;
    pond.interaction.breaking_foam = 5.0;
    pond.interaction.foam_sources = vec![FoamSource {
        center: [-8.0, 0.0],
        radius: 3.0,
        rate: 2.0,
        ..FoamSource::default()
    }];
    // A second lake far away, whose only foam comes from its breaking crests.
    let mut surf = lake(Vec::new());
    surf.waves.model = WaveModel::Gerstner;
    surf.waves.gerstner = vec![GerstnerWave {
        wavelength: 8.0,
        amplitude: 0.5,
        steepness: 1.0,
        ..GerstnerWave::default()
    }];
    surf.interaction = pond.interaction.clone();
    surf.interaction.foam_sources.clear();
    let (body, buoyancy) = floating_box([6.0, 0.0, 0.0]);
    world.spawn((id("boat"), Transform::default(), body, buoyancy));
    world.spawn((id("lake"), Transform::default(), pond));
    let far = Transform {
        position: [200.0, 0.0, 0.0],
        ..Transform::default()
    };
    let surf = world.spawn((id("surf"), far, surf)).id();
    crate::simulation::prepare(&mut world).unwrap();
    let foam = |world: &World| {
        water_at(world, Vec3::new(-8.0, -1.0, 0.0))
            .unwrap()
            .crest_foam
    };
    tick(&mut world);
    let early = foam(&world);
    for _ in 0..30 {
        tick(&mut world);
    }
    let late = foam(&world);
    assert!(late > early + 0.3, "{early} -> {late}");
    let wake = (0..=24)
        .map(|i| {
            let at = Vec3::new(i as f32 * 0.25, -1.0, 0.0);
            water_at(&world, at).unwrap().surface_height.abs()
        })
        .fold(0.0, f32::max);
    assert!(wake > 0.02, "{wake}");
    let broken = world.resource::<Waters>().bodies[&surf]
        .interaction
        .as_ref()
        .unwrap()
        .texels()
        .iter()
        .any(|t| t[1] > 0.0);
    assert!(broken, "breaking crests leave no foam");
    update_water_render(&mut world).unwrap();
    let effects = world.resource::<WaterEffectsSet>();
    let held = effects.bodies["lake"].interaction.as_ref().unwrap();
    assert!(held.texels().iter().any(|t| t[0].abs() > 0.02));
}

/// A volume that follows a hull moves with it, and a fixed volume stays.
#[test]
fn an_exclusion_volume_moves_with_the_entity_it_follows() {
    let mut world = World::new();
    install(&mut world);
    let hold = WaterExclusion {
        follow: "hull".into(),
        half_extent: [2.0, 2.0, 2.0],
        ..WaterExclusion::default()
    };
    let hull = world.spawn((id("hull"), Transform::default())).id();
    let mut lookup = EntityLookup::default();
    lookup.0.insert("hull".into(), hull);
    world.insert_resource(lookup);
    world.spawn((id("lake"), Transform::default(), lake(vec![hold])));
    let (start, moved) = (Vec3::new(0.0, -1.0, 0.0), Vec3::new(10.0, -1.0, 0.0));
    step_water(&mut world, 1.0 / 60.0).unwrap();
    assert!(water_at(&world, start).is_none());
    assert!(water_at(&world, moved).is_some());
    world.get_mut::<Transform>(hull).unwrap().position = [10.0, 0.0, 0.0];
    step_water(&mut world, 1.0 / 60.0).unwrap();
    assert!(water_at(&world, start).is_some());
    assert!(water_at(&world, moved).is_none());
}
