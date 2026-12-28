use super::*;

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
    devices.update(sample(), now);
    let first = map_actions(&mut mapper, &devices.take(now));
    assert!(first.pressed("move_right") && first.pressed("zoom"));
    let release = map_actions(&mut mapper, &devices.take(now));
    assert!(release.released("move_right") && release.released("zoom"));
    assert!(release.held.is_empty());
    assert_eq!(release.wheel, [0.0, 0.0]);
}

#[test]
fn blur_and_disconnect_release_even_latched_inputs_then_allow_a_new_press() {
    for timeout in [false, true] {
        let mut devices = Devices::default();
        let mut mapper = mapper();
        let now = Instant::now();
        let pressed = || Sample {
            down: BTreeSet::from(["Mouse:Left".into()]),
            ..sample()
        };
        devices.update(pressed(), now);
        assert!(map_actions(&mut mapper, &devices.take(now)).pressed("select"));
        assert!(map_actions(&mut mapper, &devices.take(now)).held("select"));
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
        let lost = map_actions(&mut mapper, &devices.take(after));
        assert!(!lost.focused);
        assert!(lost.released("select"));
        assert!(lost.held.is_empty());
        assert!(devices.pointer.is_none());
        devices.update(pressed(), after);
        assert!(map_actions(&mut mapper, &devices.take(after)).pressed("select"));
    }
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
