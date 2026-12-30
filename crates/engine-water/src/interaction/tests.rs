use super::*;

fn settings() -> InteractionSettings {
    InteractionSettings {
        enabled: true,
        size: [32.0, 32.0],
        resolution: 64,
        wave_speed: 4.0,
        damping: 0.2,
        ..InteractionSettings::default()
    }
}

fn calm(_: Vec2) -> f32 {
    0.0
}

fn run(field: &mut InteractionField, seconds: f32) {
    for _ in 0..(seconds * 30.0).round() as u32 {
        field.step(1.0 / 30.0, calm);
    }
}

/// Largest absolute height within 1.5 m of `p` over `seconds`.
fn peak(field: &mut InteractionField, p: Vec2, seconds: f32) -> f32 {
    let mut peak = 0.0f32;
    for _ in 0..(seconds * 30.0).round() as u32 {
        field.step(1.0 / 30.0, calm);
        for d in [-1.5, -0.75, 0.0, 0.75, 1.5] {
            peak = peak.max(field.sample(p + Vec2::new(d, 0.0)).height.abs());
        }
    }
    peak
}

#[test]
fn distant_finite_disturbances_leave_the_grid_unchanged_but_the_last_cell_is_live() {
    let mut field = InteractionField::new(settings()).unwrap();
    for axis in [Vec2::X, Vec2::Y] {
        for sign in [-1.0, 1.0] {
            field.disturb(axis * (sign * f32::MAX), 0.5, 0.25);
            field.move_body(axis * (sign * 1.0e20), Vec2::X, 0.5, 0.1);
        }
    }
    field.step(1.0 / 60.0, calm);
    assert!(field.texels().iter().all(|t| t[0] == 0.0));
    let last = Vec2::splat(15.75);
    field.disturb(last, 0.5, 0.25);
    field.step(1.0 / 60.0, calm);
    assert!(field.sample(last).height > 0.0);
}

#[test]
fn retained_frames_share_settings_but_never_live_solver_storage() {
    let mut field = InteractionField::new(InteractionSettings {
        foam_sources: vec![FoamSource::default()],
        deformers: vec![Deformer {
            texture: Some(DeformerTexture {
                width: 1,
                height: 1,
                values: vec![0.5],
            }),
            ..Deformer::default()
        }],
        ..settings()
    })
    .unwrap();
    let solver = (field.ripple.as_ptr(), field.velocity.as_ptr());
    let first = field.frame();
    let initial = first.texels().to_vec();
    let first_buffer = first.texels().as_ptr();
    field.disturb(Vec2::ZERO, 2.0, 0.25);
    field.step(1.0 / 30.0, calm);
    let second = field.frame();
    assert_ne!(first_buffer, second.texels().as_ptr());
    assert!(std::ptr::eq(first.settings(), second.settings()));
    assert_eq!(first.texels(), initial);
    assert_eq!(first.sample(Vec2::ZERO).foam, 0.0);
    let foam = second.sample(Vec2::ZERO).foam;
    assert!(foam > 0.0);
    drop(first);

    field.step(1.0 / 30.0, calm);
    assert_eq!(
        first_buffer,
        field.texels().as_ptr(),
        "released frame was not reused"
    );
    assert_eq!(solver, (field.ripple.as_ptr(), field.velocity.as_ptr()));
    assert_eq!(second.sample(Vec2::ZERO).foam, foam);
    assert!(field.sample(Vec2::ZERO).foam > foam);
    let stable = field.texels().as_ptr();
    field.step(1.0 / 30.0, calm);
    assert_eq!(
        field.texels().as_ptr(),
        stable,
        "exclusive frame should update in place"
    );
}

#[test]
fn standalone_height_validates_the_texture_and_query() {
    let textured = |texture| Deformer {
        amplitude: 2.0,
        texture: Some(texture),
        ..Deformer::default()
    };
    for invalid in [
        DeformerTexture::default(),
        DeformerTexture {
            width: 2,
            height: 2,
            values: vec![0.0; 3],
        },
        DeformerTexture {
            width: u32::MAX,
            height: 2,
            values: vec![],
        },
        DeformerTexture {
            width: 1,
            height: 1,
            values: vec![f32::NAN],
        },
    ] {
        let error = textured(invalid).height(Vec2::ZERO, 0.0).unwrap_err();
        assert_eq!(error.code, "water.interaction.deformer_texture");
    }
    let valid = textured(DeformerTexture {
        width: 1,
        height: 1,
        values: vec![-0.25],
    });
    assert_eq!(valid.height(Vec2::ZERO, 0.0).unwrap(), -0.5);
    for (p, time) in [(Vec2::NAN, 0.0), (Vec2::ZERO, f64::INFINITY)] {
        let error = valid.height(p, time).unwrap_err();
        assert_eq!(error.code, "water.interaction.invalid");
    }
}

#[test]
fn a_disturbance_propagates_across_the_grid_at_the_wave_speed() {
    let mut field = InteractionField::new(settings()).unwrap();
    field.disturb(Vec2::ZERO, 1.5, 0.5);
    let far = Vec2::new(10.0, 0.0);
    assert!(peak(&mut field, far, 1.0) < 2.0e-3, "not there yet");
    assert!(peak(&mut field, far, 3.0) > 0.01, "arrived");
}

#[test]
fn a_disturbance_reflects_from_the_bounded_edge() {
    // The same pulse, 3 m from the -x edge, in a narrow and in a wide grid: only the narrow
    // one has an edge to send it back to the probe.
    let probe = Vec2::new(-1.0, 0.0);
    let echo = |width: f32, resolution: u32| {
        let mut field = InteractionField::new(InteractionSettings {
            size: [width, width],
            resolution,
            ..settings()
        })
        .unwrap();
        field.disturb(Vec2::new(-5.0, 0.0), 1.0, 0.5);
        run(&mut field, 1.0);
        let mut sum = 0.0;
        for _ in 0..90 {
            field.step(1.0 / 30.0, calm);
            sum += field.sample(probe).height.abs();
        }
        sum
    };
    let (bounded, open) = (echo(16.0, 32), echo(64.0, 128));
    assert!((bounded - open).abs() > 0.02, "{bounded} {open}");
}

#[test]
fn ripples_damp_away_and_two_runs_are_identical() {
    let start = |damping| {
        let mut field = InteractionField::new(InteractionSettings {
            damping,
            ..settings()
        })
        .unwrap();
        field.disturb(Vec2::new(2.0, -3.0), 1.5, 0.5);
        field.step(1.0 / 30.0, calm);
        field
    };
    let energy = |f: &InteractionField| f.texels().iter().map(|t| t[0] * t[0]).sum::<f32>();
    let (mut a, mut b) = (start(1.0), start(1.0));
    let mut undamped = start(0.0);
    let before = energy(&a);
    assert!(before > 0.0, "the disturbed surface must be visible");
    run(&mut a, 6.0);
    run(&mut b, 6.0);
    run(&mut undamped, 6.0);
    assert_eq!(a, b);
    assert!(energy(&a) < before * 0.01, "{} {before}", energy(&a));
    assert!(
        energy(&undamped) >= before * 0.01,
        "undamped control lost its wave"
    );
}

#[test]
fn a_hull_launches_more_wave_energy_in_its_direction_of_travel() {
    // After a single push a pair of stationary height disturbances would send
    // equal waves both ways. A moving bow carries water along with it.
    for direction in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
        for hz in [30, 60] {
            let dt = 1.0 / hz as f32;
            let mut field = InteractionField::new(settings()).unwrap();
            field.move_body(Vec2::ZERO, direction * 6.0, 1.0, dt);
            for _ in 0..hz / 5 {
                field.step(dt, calm);
            }
            let energy = |side: Vec2| {
                field
                    .texels()
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| field.settings().position(*i).dot(side) > 0.0)
                    .map(|(_, t)| t[0] * t[0])
                    .sum::<f32>()
            };
            let (ahead, behind) = (energy(direction), energy(-direction));
            assert!(
                ahead > 2.0 * behind && behind > 0.0,
                "{direction:?} at {hz} Hz: {ahead} ahead, {behind} behind"
            );
        }
    }
}

#[test]
fn equal_displacements_above_the_wave_speed_carry_the_same_momentum() {
    let pulse = |speed: f32, body_strength| {
        let mut field = InteractionField::new(InteractionSettings {
            wave_speed: 0.5,
            body_strength,
            ..settings()
        })
        .unwrap();
        field.move_body(Vec2::ZERO, Vec2::Y * speed, 1.0, 1.0 / 30.0);
        field.step(1.0 / 30.0, calm);
        field
    };
    let slow = pulse(1.0, 1.0);
    let fast = pulse(16.0, 1.0 / 16.0);
    assert!(slow.sample(Vec2::Y * 0.5).height > 0.0);
    assert_eq!(slow.texels(), fast.texels());
}

#[test]
fn a_fast_wake_reflects_without_pumping_water_into_the_grid() {
    let push = |speed: f32, dt: f32| {
        let mut field = InteractionField::new(InteractionSettings {
            size: [0.4, 0.8],
            resolution: 8,
            wave_speed: 20.0,
            body_strength: 1.0,
            damping: 0.0,
            ..settings()
        })
        .unwrap();
        // Both lobes cross the walls. Their signed volumes cancel by symmetry.
        field.move_body(Vec2::ZERO, Vec2::X * speed, 0.35, dt);
        field.step(dt, calm);
        field
    };
    let capped = push(20.0, 0.25);
    assert_eq!(push(1.0e6, 1.0), capped);
    let volume: f32 = capped.texels().iter().map(|t| t[0]).sum();
    let displaced: f32 = capped.texels().iter().map(|t| t[0].abs()).sum();
    assert!(displaced > 0.0 && displaced.is_finite());
    assert!(volume.abs() < displaced * 1.0e-4, "{volume} / {displaced}");
    assert!(capped.texels().iter().all(|t| t[1] == 0.0 && t[2] == 0.0));
}

fn small_pond() -> InteractionSettings {
    InteractionSettings {
        enabled: true,
        size: [4.0; 2],
        resolution: 8,
        body_strength: 1.0,
        ..InteractionSettings::default()
    }
}

fn signed_height(field: &InteractionField) -> f64 {
    field.texels().iter().map(|t| f64::from(t[0])).sum()
}

#[test]
fn wake_balance_at_a_wall_applies_to_height_and_transport() {
    let mut field = InteractionField::new(small_pond()).unwrap();
    let dt = 1.0 / 60.0;
    let wall = Vec2::new(1.75, 0.25);
    field.move_body(wall, Vec2::X * 6.0, 0.5, dt);
    field.step(dt, calm);
    let volume = signed_height(&field);
    assert!(volume.abs() < 1.0e-6, "signed height {volume}");
    assert!(field.sample(wall).height > 0.0);
    assert!(field.sample(wall - Vec2::X * 0.5).height < 0.0);

    // The wall receives half the 10 cm push. The stern draws those 5 cm
    // equally from the last two cells, so their net displacements are
    // +/-2.5 cm. Their transport cancels at the wall but reaches a third cell.
    let mut resting = InteractionField::new(small_pond()).unwrap();
    resting.disturb(wall, 0.5, 0.025);
    resting.disturb(wall - Vec2::X * 0.5, 0.5, -0.025);
    resting.step(dt, calm);
    assert!((field.sample(wall).height - resting.sample(wall).height).abs() < 1.0e-6);
    assert!(field.sample(wall - Vec2::X).height > resting.sample(wall - Vec2::X).height);
}

#[test]
fn wake_balance_survives_clipping_and_subcell_offsets() {
    let dt = 1.0 / 60.0;
    for (at, direction, radius) in [
        (Vec2::new(-1.75, 0.25), -Vec2::X, 0.5),
        (Vec2::new(0.25, 1.75), Vec2::Y, 0.5),
        (Vec2::new(0.25, -1.75), -Vec2::Y, 0.5),
        (Vec2::splat(1.75), Vec2::ONE.normalize(), 0.5),
        (Vec2::splat(0.125), Vec2::X, 0.25),
    ] {
        let mut field = InteractionField::new(small_pond()).unwrap();
        field.move_body(at, direction * 6.0, radius, dt);
        field.step(dt, calm);
        assert!(field.texels().iter().any(|t| t[0].abs() > 1.0e-3), "{at:?}");
        let launch = signed_height(&field);
        assert!(launch.abs() < 1.0e-6, "{at:?} launched {launch}");
        run(&mut field, 30.0);
        let residual = signed_height(&field);
        assert!(residual.abs() < 1.0e-5, "{at:?} left {residual}");
    }
}

#[test]
fn wake_balance_keeps_the_existing_level_through_repeated_contacts() {
    let mut field = InteractionField::new(small_pond()).unwrap();
    let dt = 1.0 / 60.0;
    // A direct disturbance intentionally changes the mean water level.
    field.disturb(Vec2::splat(-1.75), 0.5, 0.25);
    for _ in 0..120 {
        field.move_body(Vec2::new(1.75, 0.25), Vec2::X * 6.0, 0.5, dt);
        field.step(dt, calm);
    }
    let forced = signed_height(&field);
    assert!((forced - 0.25).abs() < 1.0e-4, "during contact {forced}");
    run(&mut field, 30.0);
    let settled = signed_height(&field);
    assert!((settled - 0.25).abs() < 1.0e-4, "after damping {settled}");
}

#[test]
fn wake_balance_with_no_sampled_bow_leaves_foam_intact() {
    let mut field = InteractionField::new(InteractionSettings {
        foam_sources: vec![FoamSource {
            center: [1.75, 0.25],
            radius: 0.5,
            ..FoamSource::default()
        }],
        ..small_pond()
    })
    .unwrap();
    let dt = 1.0 / 60.0;
    field.move_body(Vec2::new(2.0, 0.25), Vec2::X * 6.0, 0.5, dt);
    field.step(dt, calm);
    assert!(field.texels().iter().all(|t| t[0] == 0.0));
    assert_eq!(field.sample(Vec2::new(1.75, 0.25)).foam, dt);
}

#[test]
fn a_moving_body_leaves_ripples_and_a_wake() {
    let mut field = InteractionField::new(settings()).unwrap();
    let velocity = Vec2::new(6.0, 0.0);
    let mut x = -10.0;
    for _ in 0..90 {
        x += velocity.x / 30.0;
        field.move_body(Vec2::new(x, 0.0), velocity, 1.0, 1.0 / 30.0);
        field.step(1.0 / 30.0, calm);
    }
    let strongest = |xs: std::ops::Range<i32>, z: f32| {
        xs.map(|i| field.sample(Vec2::new(i as f32 * 0.5, z)).height.abs())
            .fold(0.0, f32::max)
    };
    // The wake trails behind the body; the ripples have spread to the side of its path.
    assert!(strongest(-16..8, 0.0) > 0.005);
    assert!(strongest(-16..8, 4.0) > 0.002);
    // Well ahead of the body the water is still calm.
    assert!(strongest(28..30, 0.0) < 1.0e-3);
}

#[test]
fn shape_deformers_raise_and_lower_the_sampled_height() {
    let bow = Deformer {
        center: [-5.0, 0.0],
        half_extent: [3.0, 2.0],
        amplitude: 0.4,
        ..Deformer::default()
    };
    let shore = Deformer {
        center: [8.0, 0.0],
        half_extent: [4.0, 8.0],
        amplitude: 0.3,
        shape: DeformerShape::Ridge,
        wavelength: 8.0,
        speed: 0.0,
        ..Deformer::default()
    };
    let hollow = Deformer {
        center: [-5.0, 8.0],
        amplitude: -0.4,
        ..bow.clone()
    };
    let field = InteractionField::new(InteractionSettings {
        deformers: vec![bow, shore, hollow],
        ..settings()
    })
    .unwrap();
    let h = |x: f32, z: f32| field.sample(Vec2::new(x, z)).height;
    assert!(h(-5.0, 0.0) > 0.3);
    assert!(h(-5.0, 8.0) < -0.3);
    assert!(h(8.0, 0.0) > 0.2, "crest");
    assert!(h(8.0, 4.0) < -0.05, "trough");
    assert_eq!(h(0.0, -12.0), 0.0);
}

#[test]
fn texture_deformers_raise_and_lower_the_sampled_height() {
    let deformer = Deformer {
        half_extent: [4.0, 2.0],
        amplitude: 0.5,
        texture: Some(DeformerTexture {
            width: 2,
            height: 1,
            values: vec![1.0, -1.0],
        }),
        ..Deformer::default()
    };
    let field = InteractionField::new(InteractionSettings {
        deformers: vec![deformer],
        ..settings()
    })
    .unwrap();
    assert!(field.sample(Vec2::new(-3.0, 0.0)).height > 0.4);
    assert!(field.sample(Vec2::new(3.0, 0.0)).height < -0.4);
}

#[test]
fn foam_from_a_placed_source_persists_and_decays() {
    let mut field = InteractionField::new(InteractionSettings {
        foam_sources: vec![FoamSource {
            rate: 2.0,
            deep: 0.5,
            ..FoamSource::default()
        }],
        foam_seconds: 2.0,
        deep_foam_seconds: 8.0,
        ..settings()
    })
    .unwrap();
    run(&mut field, 1.0);
    let full = field.sample(Vec2::ZERO);
    assert!(full.foam > 0.4 && full.deep_foam > 0.4, "{full:?}");
    // Without the source the foam stays for a while, then fades; deep foam lasts longer.
    field.stop_sources();
    run(&mut field, 1.0);
    let later = field.sample(Vec2::ZERO);
    assert!(later.foam > 0.3 * full.foam && later.foam < 0.8 * full.foam);
    assert!(later.deep_foam > later.foam);
    run(&mut field, 12.0);
    assert!(field.sample(Vec2::ZERO).foam < 0.01);
}

#[test]
fn foam_from_breaking_waves_persists_and_decays() {
    let mut field = InteractionField::new(InteractionSettings {
        breaking_foam: 2.0,
        ..settings()
    })
    .unwrap();
    for _ in 0..15 {
        field.step(1.0 / 30.0, |p| if p.x > 0.0 { 1.0 } else { 0.0 });
    }
    let crest = Vec2::new(5.0, 0.0);
    let fresh = field.sample(crest).foam;
    assert!(fresh > 0.7, "{fresh}");
    assert_eq!(field.sample(Vec2::new(-5.0, 0.0)).foam, 0.0);
    run(&mut field, 3.0);
    let kept = field.sample(crest).foam;
    assert!(kept > 0.2 && kept < fresh, "{kept}");
}

#[test]
fn interaction_settings_over_the_caps_are_rejected_with_named_errors() {
    let code = |s: InteractionSettings| s.validate().unwrap_err().code;
    assert!(settings().validate().is_ok());
    assert_eq!(
        code(InteractionSettings {
            resolution: MAX_GRID_RESOLUTION + 1,
            ..settings()
        }),
        "water.interaction.resolution"
    );
    assert_eq!(
        code(InteractionSettings {
            deformers: vec![Deformer::default(); MAX_DEFORMERS + 1],
            ..settings()
        }),
        "water.interaction.deformers"
    );
    let side = MAX_DEFORMER_TEXTURE + 1;
    assert_eq!(
        code(InteractionSettings {
            deformers: vec![Deformer {
                texture: Some(DeformerTexture {
                    width: side,
                    height: 1,
                    values: vec![0.0; side as usize],
                }),
                ..Deformer::default()
            }],
            ..settings()
        }),
        "water.interaction.deformer_texture"
    );
    assert_eq!(
        code(InteractionSettings {
            foam_sources: vec![FoamSource::default(); MAX_FOAM_SOURCES + 1],
            ..settings()
        }),
        "water.interaction.foam_sources"
    );
}
