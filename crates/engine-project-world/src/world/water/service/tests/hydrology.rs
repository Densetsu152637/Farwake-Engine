//! Dynamic body admission, water selection, displacement and river work limits.
use super::*;
use crate::simulation::physics::Motion;
use crate::world::water::{MAX_BUOYANT_BODIES, failure};
use engine_water::DeformerTexture;

fn active_pond(exclusions: Vec<WaterExclusion>) -> WaterBodyComponent {
    let mut pond = lake(exclusions);
    pond.interaction.enabled = true;
    pond.interaction.size = [16.0; 2];
    pond.interaction.resolution = 32;
    pond
}

fn disturbed(world: &World, water: Entity) -> bool {
    world.resource::<Waters>().bodies[&water]
        .interaction
        .as_ref()
        .unwrap()
        .texels()
        .iter()
        .any(|t| t[0] != 0.0)
}

fn prepare_tick(world: &mut World) {
    crate::simulation::prepare(world).unwrap();
    step_water(world, 1.0 / 60.0).unwrap();
}

#[test]
fn unchanged_texture_and_grid_storage_is_not_reallocated_each_tick() {
    use engine_water::{MAX_DEFORMER_TEXTURE, MAX_DEFORMERS};

    let side = MAX_DEFORMER_TEXTURE;
    let texels = side.pow(2) as usize;
    let texture_bytes = (texels * size_of::<f32>()) as u64;
    let control = allocation_counter::measure(|| {
        std::hint::black_box(vec![0.0f32; texels]);
    });
    assert!(control.bytes_total >= texture_bytes, "counter is inactive");

    for (enabled, publish) in [(false, false), (true, false), (true, true)] {
        let mut world = World::new();
        install(&mut world);
        world.insert_resource(WaterGpuRenderer);
        let mut pond = active_pond(vec![]);
        pond.interaction.enabled = enabled;
        pond.interaction.resolution = 128;
        pond.interaction.deformers = vec![
            Deformer {
                texture: Some(DeformerTexture {
                    width: side,
                    height: side,
                    values: vec![0.0; texels]
                }),
                ..Deformer::default()
            };
            MAX_DEFORMERS
        ];
        world.spawn((id("lake"), Transform::default(), pond));
        let advance = |world: &mut World| {
            step_water(world, 1.0 / 60.0).unwrap();
            if publish {
                update_water_render(world).unwrap();
            }
        };
        // The render set holds one frame while the solver writes the next.
        for _ in 0..3 {
            advance(&mut world);
        }
        let stats = allocation_counter::measure(|| advance(&mut world));
        println!("interaction={enabled}, retained={publish}: {stats:?}");
        // Even one texture clone or one new ripple buffer would exceed this limit.
        assert!(stats.bytes_total < texture_bytes, "{stats:?}");
    }
}

#[test]
fn retained_render_snapshots_keep_previous_heights_and_revision() {
    let mut world = physics_world();
    world.insert_resource(WaterGpuRenderer);
    world.spawn((id("lake"), Transform::default(), active_pond(vec![])));
    world.spawn((
        id("boat"),
        Transform::default(),
        floating_box([3.0, 0.0, 0.0]),
    ));
    prepare_tick(&mut world);
    update_water_render(&mut world).unwrap();
    let snapshot = |world: &World| {
        world.resource::<WaterEffectsSet>().bodies["lake"]
            .interaction
            .as_ref()
            .unwrap()
            .clone()
    };
    let held = snapshot(&world);
    let initial = held.texels().to_vec();
    let revision = held.revision();
    step_water(&mut world, 1.0 / 60.0).unwrap();
    update_water_render(&mut world).unwrap();
    let current = snapshot(&world);
    assert_eq!(held.revision(), revision);
    assert_eq!(held.texels(), initial);
    assert!(current.revision() > revision);
    assert!(current.texels() != held.texels());
    assert!(std::ptr::eq(current.settings(), held.settings()));
}

#[test]
fn only_the_first_1024_authored_ids_receive_buoyancy_and_raise_wakes() {
    let mut world = physics_world();
    let lake = world
        .spawn((id("lake"), Transform::default(), active_pond(vec![])))
        .id();
    let mut boats = Vec::new();
    for index in (0..=MAX_BUOYANT_BODIES).rev() {
        let moving = index == MAX_BUOYANT_BODIES;
        let velocity = if moving { [3.0, 0.0, 0.0] } else { [0.0; 3] };
        let boat = world
            .spawn((
                id(&format!("boat-{index:04}")),
                Transform::default(),
                floating_box(velocity),
            ))
            .id();
        boats.push(boat);
    }
    prepare_tick(&mut world);
    assert!(buoyancy_status(&world, boats[0]).is_none());
    assert!(buoyancy_status(&world, boats[1]).is_some());
    assert!(!disturbed(&world, lake));
    world.entity_mut(boats[1]).remove::<BuoyancyComponent>();
    prepare_tick(&mut world);
    assert!(buoyancy_status(&world, boats[0]).is_some());
    assert!(disturbed(&world, lake));
}

#[test]
fn kinematic_bodies_cannot_emit_buoyancy_wakes() {
    let mut world = physics_world();
    let pond = world
        .spawn((id("lake"), Transform::default(), active_pond(vec![])))
        .id();
    let (mut hull, buoyant) = floating_box([3.0, 0.0, 0.0]);
    hull.motion = Motion::Kinematic;
    let boat = world
        .spawn((id("boat"), Transform::default(), hull, buoyant))
        .id();
    prepare_tick(&mut world);
    let notes = buoyancy_status(&world, boat).unwrap().notes;
    assert!(notes.iter().any(|n| n.contains("only dynamic")));
    assert!(!disturbed(&world, pond));
}

#[test]
fn the_current_dry_volume_blocks_cargo_wakes_but_the_hulls_own_volume_does_not() {
    let mut world = physics_world();
    let door = spawn_followed(&mut world, "door", Vec3::ZERO);
    let hull = spawn_followed(&mut world, "hull", Vec3::ZERO);
    world.entity_mut(hull).insert(floating_box([3.0, 0.0, 0.0]));
    let volumes = ["door", "hull"].map(|name| WaterExclusion {
        follow: name.into(),
        half_extent: [1.0; 3],
        ..WaterExclusion::default()
    });
    let pond = world
        .spawn((
            id("lake"),
            Transform::default(),
            active_pond(volumes.into()),
        ))
        .id();
    prepare_tick(&mut world);
    assert!(!disturbed(&world, pond));
    assert_eq!(buoyancy_status(&world, hull).unwrap().submerged_volume, 0.0);
    world.get_mut::<Transform>(door).unwrap().position[0] = 5.0;
    step_water(&mut world, 1.0 / 60.0).unwrap();
    assert!(disturbed(&world, pond));
    assert!(buoyancy_status(&world, hull).unwrap().submerged_volume > 0.0);
}

#[test]
fn wakes_follow_the_selected_or_highest_lake_and_skip_dry_caves() {
    for (selection, dry, height, expected) in [
        ("lower", false, 0.25, [true, false]),
        ("", false, 0.25, [false, true]),
        ("", true, 0.25, [true, false]),
        ("upper", true, 0.25, [false, false]),
        // The upper surface is wet, but too far above the boat to wake.
        ("", true, 5.0, [true, false]),
        ("upper", true, 5.0, [false, false]),
    ] {
        let mut world = physics_world();
        let (body, mut buoyant) = floating_box([3.0, 0.0, 0.0]);
        buoyant.water = selection.into();
        world.spawn((id("boat"), Transform::default(), body, buoyant));
        let lower = world
            .spawn((id("lower"), Transform::default(), active_pond(vec![])))
            .id();
        let transform = Transform {
            position: [0.0, height, 0.0],
            ..Transform::default()
        };
        let cave = WaterExclusion {
            center: [0.0, -height, 0.0],
            half_extent: [1.0; 3],
            ..WaterExclusion::default()
        };
        let exclusions = if dry { vec![cave] } else { vec![] };
        let upper = world
            .spawn((id("upper"), transform, active_pond(exclusions)))
            .id();
        prepare_tick(&mut world);
        assert_eq!(
            [disturbed(&world, lower), disturbed(&world, upper)],
            expected,
            "selection {selection:?}, dry cave {dry}, upper surface {height}"
        );
    }
}

#[test]
fn automatic_buoyancy_uses_scaled_and_inherited_physical_dimensions() {
    for inherited in [false, true] {
        let mut world = physics_world();
        world.spawn((id("lake"), Transform::default(), active_pond(vec![])));
        let root = spawn_followed(&mut world, "root", Vec3::new(0.0, 1.5, 0.0));
        world.get_mut::<Transform>(root).unwrap().scale = [1.0, 8.0, 1.0];
        let hull = if inherited {
            world
                .spawn((
                    id("child"),
                    crate::Parent("root".into()),
                    Transform::default(),
                ))
                .id()
        } else {
            root
        };
        world.entity_mut(hull).insert(floating_box([0.0; 3]));
        prepare_tick(&mut world);
        let status = buoyancy_status(&world, hull).unwrap();
        assert!((status.submerged_volume - 2.5).abs() < 1.0e-5, "{status:?}");
    }
}

#[test]
fn scaled_round_primitives_displace_half_their_physical_volume_at_the_surface() {
    use std::f32::consts::PI;

    for (shape, displaced) in [
        (Shape::Ball, 2.0 * PI / 3.0),
        (Shape::Cylinder, PI),
        (Shape::Capsule, 5.0 * PI / 3.0),
    ] {
        let mut world = physics_world();
        world.spawn((id("pond"), Transform::default(), lake(vec![])));
        let pose = Transform {
            scale: [2.0; 3],
            ..Transform::default()
        };
        let collider = PhysicsBody3D {
            shape,
            radius: 0.5,
            half_height: 0.5,
            ..PhysicsBody3D::default()
        };
        let hull = world
            .spawn((id("hull"), pose, collider, BuoyancyComponent::default()))
            .id();
        prepare_tick(&mut world);
        let volume = buoyancy_status(&world, hull).unwrap().submerged_volume;
        assert!((volume - displaced).abs() < 1.0e-5, "{shape:?}: {volume}");
    }
}

#[test]
fn authored_points_volume_and_slab_height_keep_their_explicit_values() {
    let mut world = physics_world();
    world.spawn((id("lake"), Transform::default(), lake(vec![])));
    let pose = Transform {
        scale: [2.0; 3],
        ..Transform::default()
    };
    let buoyant = BuoyancyComponent {
        points: vec![[0.0, 0.25, 0.0]],
        volume: 4.0,
        point_height: 1.0,
        ..BuoyancyComponent::default()
    };
    let hull = world
        .spawn((id("hull"), pose, PhysicsBody3D::default(), buoyant))
        .id();
    prepare_tick(&mut world);
    let status = buoyancy_status(&world, hull).unwrap();
    assert!((status.submerged_volume - 1.0).abs() < 1.0e-5, "{status:?}");
}

#[test]
fn signed_texture_heights_change_sampled_water_and_actual_displacement() {
    let mut world = physics_world();
    let mut pond = active_pond(vec![]);
    pond.interaction.deformers.push(Deformer {
        amplitude: 0.25,
        half_extent: [6.0, 4.0],
        texture: Some(DeformerTexture {
            width: 2,
            height: 1,
            values: vec![1.0, -1.0],
        }),
        ..Deformer::default()
    });
    world.spawn((id("pond"), Transform::default(), pond));
    let boxes = [-4.0, 4.0].map(|x| {
        let entity = spawn_followed(&mut world, &format!("box-{x}"), Vec3::X * x);
        world.entity_mut(entity).insert(floating_box([0.0; 3]));
        entity
    });
    prepare_tick(&mut world);
    for ((hull, x), height) in boxes.into_iter().zip([-4.0, 4.0]).zip([0.25, -0.25]) {
        let sample = water_at(&world, Vec3::X * x).unwrap();
        let displaced = buoyancy_status(&world, hull).unwrap().submerged_volume;
        assert_eq!(sample.surface_height, height);
        assert!((displaced - (0.5 + height)).abs() < 1.0e-5);
    }
}

fn foaming_river(points: usize, subdivisions: u32, resolution: u32) -> WaterBodyComponent {
    let mut river = active_pond(vec![]);
    river.kind = WaterKind::River;
    river.interaction.size = [32.0; 2];
    river.interaction.resolution = resolution;
    river.interaction.breaking_foam = 5.0;
    river.river.points = (0..points).map(|i| [i as f32 * 4.0, 0.0, 0.0]).collect();
    river.river.subdivisions = subdivisions;
    river.waves.model = WaveModel::Gerstner;
    river.waves.gerstner = vec![GerstnerWave {
        wavelength: 8.0,
        amplitude: 0.5,
        steepness: 1.0,
        ..GerstnerWave::default()
    }];
    river
}

#[test]
fn folded_fft_at_zero_threshold_leaves_persistent_surface_and_deep_foam() {
    let mut world = World::new();
    install(&mut world);
    let mut pond = active_pond(vec![]);
    pond.waves.model = WaveModel::Fft;
    pond.waves.fft.resolution = 32;
    pond.waves.fft.patch_length = 16.0;
    pond.waves.fft.amplitude = 100.0;
    pond.waves.fft.choppiness = 2.0;
    pond.waves.fft.seed = 1;
    pond.optics.foam_threshold = 0.0;
    pond.interaction.breaking_foam = 6.0;
    let water = world.spawn((id("surf"), Transform::default(), pond)).id();
    step_water(&mut world, 1.0 / 60.0).unwrap();
    let mut waters = world.resource_mut::<Waters>();
    let body = waters.bodies.get_mut(&water).unwrap();
    // Pick an actual folded crest at a cell centre in the 16 m, 32² interaction grid.
    let cell = (0..32 * 32)
        .find(|i| {
            let at = glam::Vec2::new((i % 32) as f32, (i / 32) as f32) * 0.5 - 7.75;
            let sample = body.surface.sample(at, &engine_water::NoGround).unwrap();
            sample.determinant <= 0.0 && sample.crest_foam == 1.0
        })
        .expect("the seeded FFT patch must fold at a sampled position");
    let field = body.interaction.as_mut().unwrap();
    let before = field.texels()[cell];
    assert!(
        before[1] > 0.0 && before[2] > 0.0,
        "missing foam {before:?}"
    );
    // Remove the crest input. Each layer must survive and decay independently.
    field.step(1.0 / 60.0, |_| 0.0);
    let after = field.texels()[cell];
    for layer in [1, 2] {
        assert!(
            after[layer] > 0.0 && after[layer] < before[layer],
            "{before:?} -> {after:?}"
        );
    }
}

#[test]
fn choppy_fft_at_zero_threshold_still_obeys_the_river_foam_limit() {
    use super::super::interaction::sample_crests;

    let mut river = foaming_river(3, 64, 256);
    river.waves.model = WaveModel::Fft;
    river.optics.foam_threshold = 0.0;
    assert!(sample_crests(&river).is_err());
    river.river.subdivisions = 32;
    assert!(sample_crests(&river).unwrap());
    river.waves.fft.choppiness = 0.0;
    assert!(!sample_crests(&river).unwrap());
}

#[test]
fn river_foam_budget_includes_the_limit_and_skips_inactive_crest_sampling() {
    use super::super::interaction::sample_crests;

    // 256² cells times 64 segments exactly meets the limit.
    assert!(sample_crests(&foaming_river(2, 64, 256)).unwrap());
    let mut river = foaming_river(256, 64, 256);
    river.interaction.enabled = false;
    assert!(!sample_crests(&river).unwrap());
    river.interaction.enabled = true;
    river.interaction.breaking_foam = 0.0;
    assert!(!sample_crests(&river).unwrap());
    river.interaction.breaking_foam = 1.0;
    river.optics.foam_threshold = 0.0;
    assert!(!sample_crests(&river).unwrap());
    river.optics.foam_threshold = 0.4;
    river.waves.gerstner.clear();
    assert!(!sample_crests(&river).unwrap());

    river.waves.model = WaveModel::None;
    let mut world = World::new();
    install(&mut world);
    let water = world.spawn((id("flat"), Transform::default(), river)).id();
    step_water(&mut world, 1.0 / 60.0).unwrap();
    assert!(failure(&world, water).is_none());
    let body = &world.resource::<Waters>().bodies[&water];
    assert!(!body.sample_crests);
    let field = body.interaction.as_ref().unwrap();
    assert_eq!(field.texels().len(), 256 * 256);
    assert!(field.texels().iter().all(|t| t[1] == 0.0));
}

#[test]
fn a_skipped_river_reports_one_error_and_recovers_after_reducing_the_grid() {
    use crate::runtime::RuntimeLog;
    use crate::world::water::sample_world;

    let mut world = World::new();
    install(&mut world);
    world.insert_resource(RuntimeLog::default());
    let large = world
        .spawn((
            id("large"),
            Transform::default(),
            foaming_river(10, 32, 128),
        ))
        .id();
    world.spawn((id("other"), Transform::default(), lake(vec![])));
    for _ in 0..2 {
        step_water(&mut world, 1.0 / 60.0).unwrap();
    }
    let log = &world.resource::<RuntimeLog>().0;
    assert_eq!(log.len(), 1, "{log:?}");
    let code = "water.interaction.river_foam_budget";
    assert!(log[0].contains(code));
    let error = sample_world(&world, 2, &[], Some("large")).unwrap_err();
    assert_eq!(error.diagnostics[0].code, code);
    let valid = sample_world(&world, 2, &[], None).unwrap();
    assert_eq!(valid.bodies.len(), 1);
    assert_eq!(valid.bodies[0].id, "other");

    world
        .get_mut::<WaterBodyComponent>(large)
        .unwrap()
        .interaction
        .resolution = 16;
    step_water(&mut world, 1.0 / 60.0).unwrap();
    assert!(failure(&world, large).is_none());
    let recovered = sample_world(&world, 3, &[], Some("large")).unwrap();
    assert!(recovered.bodies.iter().any(|b| b.id == "large"));
}

#[test]
fn oversized_river_crest_work_is_reported_while_small_breakers_still_emit_foam() {
    let mut world = World::new();
    install(&mut world);
    let large = world
        .spawn((
            id("large"),
            Transform::default(),
            foaming_river(10, 32, 128),
        ))
        .id();
    let small = world
        .spawn((id("small"), Transform::default(), foaming_river(6, 4, 64)))
        .id();
    step_water(&mut world, 1.0 / 60.0).unwrap();
    let reason = failure(&world, large).expect("over-budget river must be skipped");
    assert!(
        reason.contains("water.interaction.river_foam_budget"),
        "{reason}"
    );
    let field = world.resource::<Waters>().bodies[&small]
        .interaction
        .as_ref()
        .unwrap();
    assert!(field.texels().iter().any(|t| t[1] > 0.0));
}
