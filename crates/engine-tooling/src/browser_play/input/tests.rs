use super::*;
use engine_core::bevy_ecs::world::World;
use engine_project::input::poll_devices;

/// Match Runtime::before_app_tick, which applies a second focus gate after mapping.
fn tick(
    devices: &mut Devices,
    now: Instant,
    mapper: &mut ActionMapper,
    world: &mut World,
) -> ActionFrame {
    poll_devices(world, mapper.sample(&devices.take(now)))
}

fn sample() -> Sample {
    Sample {
        epoch: 1,
        sequence: 1,
        focused: true,
        down: BTreeSet::new(),
        pressed: BTreeSet::from(["Key:Right".into()]),
        pointer: Some([320.0, 180.0]),
        wheel: [0.0, 1.0],
    }
}

fn mapper() -> ActionMapper {
    ActionMapper::new(
        [
            ("move_right".into(), vec!["Key:Right".into()]),
            ("select".into(), vec!["Mouse:Left".into()]),
            ("zoom".into(), vec!["Mouse:WheelUp".into()]),
        ]
        .into(),
    )
    .unwrap()
}

#[test]
fn complete_sample_latches_a_brief_tap_and_consumes_wheel_once() {
    let mut devices = Devices::default();
    let now = Instant::now();
    let mut mapper = mapper();
    let mut world = World::new();
    assert!(!tick(&mut devices, now, &mut mapper, &mut world).focused);
    devices.update(sample(), now);
    let neutral = tick(&mut devices, now, &mut mapper, &mut world);
    assert!(neutral.focused && neutral.held.is_empty() && neutral.pressed.is_empty());
    assert_eq!(neutral.wheel, [0.0, 0.0]);
    let first = tick(&mut devices, now, &mut mapper, &mut world);
    assert!(first.pressed("move_right") && first.pressed("zoom"));
    assert_eq!(first.wheel, [0.0, 1.0]);
    assert_eq!(devices.pointer, Some([320.0, 180.0]));
    let release = tick(&mut devices, now, &mut mapper, &mut world);
    assert!(release.released("move_right") && release.released("zoom"));
    assert!(release.held.is_empty());
    assert_eq!(release.wheel, [0.0, 0.0]);
    devices.update(sample(), now);
    assert!(tick(&mut devices, now, &mut mapper, &mut world).pressed("move_right"));
}

#[test]
fn blur_and_disconnect_release_even_latched_inputs_then_allow_a_new_press() {
    for timeout in [false, true] {
        let mut devices = Devices::default();
        let mut mapper = mapper();
        let mut world = World::new();
        let now = Instant::now();
        let pressed = || Sample {
            down: BTreeSet::from(["Mouse:Left".into()]),
            pressed: BTreeSet::from(["Mouse:Left".into(), "Key:Right".into()]),
            ..sample()
        };
        devices.update(pressed(), now);
        assert!(
            tick(&mut devices, now, &mut mapper, &mut world)
                .held
                .is_empty()
        );
        assert!(tick(&mut devices, now, &mut mapper, &mut world).pressed("select"));
        assert!(tick(&mut devices, now, &mut mapper, &mut world).held("select"));
        devices.update(pressed(), now);
        let after = if timeout {
            now + INPUT_TIMEOUT
        } else {
            devices.update(
                Sample {
                    focused: false,
                    ..sample()
                },
                now,
            );
            now
        };
        let lost = tick(&mut devices, after, &mut mapper, &mut world);
        assert!(!lost.focused);
        assert!(lost.released("select"));
        assert!(lost.held.is_empty());
        assert!(devices.pointer.is_none());
        devices.update(pressed(), after);
        let neutral = tick(&mut devices, after, &mut mapper, &mut world);
        assert!(neutral.focused && neutral.pressed.is_empty());
        let regained = tick(&mut devices, after, &mut mapper, &mut world);
        assert!(regained.pressed("select") && regained.pressed("move_right"));
        assert!(regained.pressed("zoom"));
        assert_eq!(devices.pointer, Some([320.0, 180.0]));
    }
}

#[test]
fn a_late_held_snapshot_cannot_resurrect_input_without_a_fresh_press() {
    let mut devices = Devices::default();
    let mut mapper = mapper();
    let mut world = World::new();
    let now = Instant::now();
    let right = || Sample {
        down: BTreeSet::from(["Key:Right".into()]),
        wheel: [0.0, 0.0],
        ..sample()
    };
    devices.update(right(), now);
    tick(&mut devices, now, &mut mapper, &mut world);
    assert!(tick(&mut devices, now, &mut mapper, &mut world).pressed("move_right"));
    let late = now + INPUT_TIMEOUT;
    // The heartbeat arrives before another simulation step can observe the timeout.
    devices.update(
        Sample {
            pressed: BTreeSet::new(),
            ..right()
        },
        late,
    );
    assert!(tick(&mut devices, late, &mut mapper, &mut world).released("move_right"));
    assert!(!tick(&mut devices, late, &mut mapper, &mut world).held("move_right"));
    devices.update(right(), late);
    assert!(tick(&mut devices, late, &mut mapper, &mut world).pressed("move_right"));
}

#[test]
fn only_bounded_physical_input_reaches_the_mapper() {
    assert!(sample().valid());
    for key in [
        "move_right",
        "Gamepad:A",
        "Mouse:WheelLeft",
        "Key:ArrowRight",
    ] {
        assert!(
            !Sample {
                down: BTreeSet::from([key.to_owned()]),
                ..sample()
            }
            .valid()
        );
    }
    for pointer in [[-1.0, 2.0], [640.1, 40.0], [100.0, 361.0], [f32::NAN, 1.0]] {
        assert!(
            !Sample {
                pointer: Some(pointer),
                ..sample()
            }
            .valid()
        );
    }
    assert!(
        !Sample {
            wheel: [0.0, 33.0],
            ..sample()
        }
        .valid()
    );
}
