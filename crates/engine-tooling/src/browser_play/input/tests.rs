use super::*;
use engine_core::bevy_ecs::world::World;
use engine_project::input::poll_devices;
use engine_project::ui_tree::{GameUi, UiLength, UiNode, UiRoot, UiStyle, UiTree, UiWidget};

const A: Point = [60.0, 40.0];
const B: Point = [360.0, 190.0];

fn sample(events: Vec<Event>, pointer: Option<Point>) -> Sample {
    Sample {
        epoch: 1,
        sequence: 1,
        focused: true,
        pointer,
        events,
    }
}

fn down() -> Event {
    Event::Down {
        token: "Key:Right".into(),
        pointer: None,
    }
}

fn up() -> Event {
    Event::Up {
        token: "Key:Right".into(),
        pointer: None,
    }
}

fn wheel(pointer: Point) -> Event {
    Event::Wheel {
        delta: [0.0, 1.0],
        pointer,
    }
}

fn click(pointer: Point) -> Vec<Event> {
    vec![
        Event::Down {
            token: "Mouse:Left".into(),
            pointer: Some(pointer),
        },
        Event::Up {
            token: "Mouse:Left".into(),
            pointer: Some(pointer),
        },
    ]
}

struct Input {
    devices: Devices,
    mapper: ActionMapper,
    world: World,
    now: Instant,
}

impl Input {
    fn new() -> Self {
        let mapper = ActionMapper::new(
            [
                ("move_right".into(), vec!["Key:Right".into()]),
                ("ui_click".into(), vec!["Mouse:Left".into()]),
                ("secondary".into(), vec!["Mouse:Right".into()]),
                ("zoom".into(), vec!["Mouse:WheelUp".into()]),
            ]
            .into(),
        )
        .unwrap();
        Self {
            devices: Devices::default(),
            mapper,
            world: World::new(),
            now: Instant::now(),
        }
    }

    fn send(&mut self, events: Vec<Event>, pointer: Option<Point>) {
        let sample = sample(events, pointer);
        assert!(sample.valid());
        assert!(self.devices.update(sample, self.now));
    }

    fn tick(&mut self) -> ActionFrame {
        // A 2x fit leaves 40 pixels to each side and 20 above and below.
        let camera = engine_project::Camera2D {
            logical_size: [280, 160],
            ..Default::default()
        };
        let (frame, _) = self
            .devices
            .map_sample(self.now, &camera, &mut self.mapper)
            .unwrap();
        self.now += Duration::from_millis(17);
        // Runtime::before_app_tick applies a second focus gate after mapping.
        poll_devices(&mut self.world, frame)
    }
}

#[test]
fn complete_sample_latches_a_brief_tap_and_consumes_wheel_once() {
    let mut input = Input::new();
    assert!(!input.tick().focused);
    input.send(vec![down(), up(), wheel(A)], Some(B));
    let neutral = input.tick();
    assert!(neutral.focused && neutral.held.is_empty() && neutral.pressed.is_empty());
    assert_eq!(neutral.wheel, [0.0, 0.0]);
    assert!(input.tick().pressed("move_right"));
    let release = input.tick();
    assert!(release.released("move_right") && release.held.is_empty());
    let zoom = input.tick();
    assert!(zoom.pressed("zoom"));
    assert_eq!(zoom.wheel, [0.0, 1.0]);
    assert_eq!(zoom.pointer, [10.0, 10.0]);
    let after = input.tick();
    assert!(after.released("zoom"));
    assert_eq!(after.wheel, [0.0, 0.0]);
    assert_eq!(after.pointer, [160.0, 85.0]);
}

#[test]
fn releasing_one_chord_button_keeps_the_other_button_and_keyboard_held() {
    let mut input = Input::new();
    let press = |name: &str, point| Event::Down {
        token: format!("Mouse:{name}"),
        pointer: Some(point),
    };
    let release = |name: &str, point| Event::Up {
        token: format!("Mouse:{name}"),
        pointer: Some(point),
    };
    input.send(
        vec![
            down(),
            press("Left", A),
            press("Right", B),
            release("Left", A),
            press("Left", B),
            release("Left", B),
            release("Right", B),
        ],
        None,
    );
    assert!(input.tick().held.is_empty());
    assert!(input.tick().pressed("move_right"));
    assert!(input.tick().pressed("ui_click"));
    assert!(input.tick().pressed("secondary"));
    let right_only = input.tick();
    assert!(right_only.released("ui_click"));
    assert_eq!(
        right_only.held,
        BTreeSet::from(["move_right".into(), "secondary".into()])
    );
    assert!(input.tick().pressed("ui_click"));
    assert!(input.tick().released("ui_click"));
    let keyboard_only = input.tick();
    assert!(keyboard_only.released("secondary"));
    assert_eq!(keyboard_only.held, BTreeSet::from(["move_right".into()]));
}

#[test]
fn double_tap_and_held_release_repress_keep_order_without_auto_repeat() {
    let mut input = Input::new();
    input.send(vec![down(), up(), down(), up()], None);
    assert!(input.tick().held.is_empty());
    for _ in 0..2 {
        assert!(input.tick().pressed("move_right"));
        assert!(input.tick().released("move_right"));
    }
    input.send(vec![down()], None);
    assert!(input.tick().pressed("move_right"));
    input.send(vec![], None);
    let held = input.tick();
    assert!(held.held("move_right") && !held.pressed("move_right"));
    input.send(vec![up(), down()], None);
    assert!(input.tick().released("move_right"));
    assert!(input.tick().pressed("move_right"));
    assert!(input.tick().pressed.is_empty());
}

#[test]
fn blur_and_disconnect_release_even_latched_inputs_then_allow_a_new_press() {
    for timeout in [false, true] {
        let mut input = Input::new();
        input.send(vec![down()], None);
        assert!(input.tick().held.is_empty());
        assert!(input.tick().pressed("move_right"));
        input.send(vec![up(), down(), wheel(B)], Some(B));
        if timeout {
            input.now += INPUT_TIMEOUT;
        } else {
            let blur = Sample {
                focused: false,
                ..sample(vec![], None)
            };
            assert!(input.devices.update(blur, input.now));
        }
        let lost = input.tick();
        assert!(!lost.focused);
        assert!(lost.released("move_right") && lost.held.is_empty());
        assert!(input.devices.pointer.is_none());
        input.send(vec![down(), up(), wheel(A)], Some(B));
        let neutral = input.tick();
        assert!(neutral.focused && neutral.pressed.is_empty());
        assert!(input.tick().pressed("move_right"));
        assert!(input.tick().released("move_right"));
        assert!(input.tick().pressed("zoom"));
        assert_eq!(input.devices.pointer, Some(A));
    }
}

#[test]
fn blur_cancels_held_mouse_and_pending_clicks() {
    let mut input = Input::new();
    input.send(click(A), None);
    input.tick();
    assert!(input.tick().pressed("ui_click"));
    input.send(click(B), Some(B));
    let blur = Sample {
        focused: false,
        ..sample(vec![], None)
    };
    assert!(input.devices.update(blur, input.now));
    let lost = input.tick();
    assert!(lost.released("ui_click") && !lost.focused);
    input.send(vec![], None);
    input.tick();
    assert!(input.tick().held.is_empty());
    input.send(click(A), None);
    assert!(input.tick().pressed("ui_click"));
}

#[test]
fn a_late_heartbeat_cannot_resurrect_input_without_a_fresh_press() {
    let mut input = Input::new();
    input.send(vec![down()], None);
    input.tick();
    assert!(input.tick().pressed("move_right"));
    input.now += INPUT_TIMEOUT;
    input.send(vec![], None);
    assert!(input.tick().released("move_right"));
    assert!(!input.tick().held("move_right"));
    input.send(vec![down()], None);
    assert!(input.tick().pressed("move_right"));
}

fn button(id: &str, offset: Point) -> UiNode {
    UiNode {
        id: id.into(),
        widget: UiWidget::Button {
            text: id.into(),
            action: "play".into(),
        },
        style: UiStyle {
            offset,
            padding: 0.0,
            width: UiLength::Pixels(40.0),
            height: UiLength::Pixels(24.0),
            ..Default::default()
        },
        ..Default::default()
    }
}

#[test]
fn click_hits_its_original_widget_after_movement_or_leave_across_camera_bars() {
    for hover in [Some(B), None] {
        let nodes = vec![button("left", [0.0, 0.0]), button("right", [150.0, 75.0])];
        let root = UiRoot {
            tree: UiTree { nodes },
            ..Default::default()
        };
        let mut roots = [("hud".into(), root)];
        let mut ui = GameUi::default();
        let mut input = Input::new();
        input.send(click(A), hover);
        input.send(click(B), hover);
        assert!(input.tick().pressed.is_empty());
        for (target, point) in [("left", A), ("right", B)] {
            let press = input.tick();
            assert!(press.pointer_3d.is_some());
            assert_eq!(input.devices.pointer, Some(point));
            let hits = ui.tick(&mut roots, [280, 160], &press).unwrap();
            assert_eq!(hits[0].node, target);
            let release = input.tick();
            assert!(release.released("ui_click"));
            assert_eq!(release.pointer, press.pointer);
            ui.tick(&mut roots, [280, 160], &release).unwrap();
        }
        let idle = input.tick();
        assert_eq!(input.devices.pointer, hover);
        if hover.is_none() {
            assert!(idle.pointer[0] < 0.0 && idle.pointer_3d.is_none());
        }
    }
}

#[test]
fn overflow_rejects_whole_batches_and_heartbeats_do_not_keep_pending_edges_alive() {
    let mut input = Input::new();
    input.send((0..MAX_BATCH).map(|_| down()).collect(), None);
    let extra = sample((0..MAX_BATCH).map(|_| up()).collect(), None);
    assert!(!input.devices.update(extra, input.now));
    assert_eq!(input.devices.pending.len(), MAX_BATCH);
    input.tick();
    assert!(input.tick().pressed("move_right"));
    input.now += INPUT_TIMEOUT / 2;
    input.send(vec![], None);
    input.now += INPUT_TIMEOUT / 2;
    let expired = input.tick();
    assert!(!expired.focused && expired.held.is_empty());
    assert!(input.devices.pending.is_empty());
}

#[test]
fn only_bounded_physical_input_reaches_the_mapper() {
    for token in [
        "move_right",
        "Gamepad:A",
        "Mouse:WheelLeft",
        "Key:ArrowRight",
        "Mouse:Left",
    ] {
        let event = Event::Down {
            token: token.into(),
            pointer: None,
        };
        assert!(!sample(vec![event], None).valid());
    }
    for pointer in [[-1.0, 2.0], [640.1, 40.0], [100.0, 361.0], [f32::NAN, 1.0]] {
        assert!(!sample(vec![], Some(pointer)).valid());
        assert!(!sample(click(pointer), None).valid());
        assert!(!sample(vec![wheel(pointer)], None).valid());
    }
    assert!(
        !sample(
            vec![Event::Wheel {
                delta: [0.0, 33.0],
                pointer: A
            }],
            None
        )
        .valid()
    );
    assert!(!sample((0..=MAX_BATCH).map(|_| down()).collect(), None).valid());
}
