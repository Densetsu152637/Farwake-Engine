use engine_animation::{graph::*, *};
use engine_graph::GraphDocument;
use serde_json::{Value, json};
use std::{cell::Cell, collections::BTreeMap, sync::Arc};

// pelvis 0; left leg 1..3; right leg 4..6; left arm 7..9; right arm 10..12; head 13.
const PARENTS: [Option<usize>; 14] = [
    None,
    Some(0),
    Some(1),
    Some(2),
    Some(0),
    Some(4),
    Some(5),
    Some(0),
    Some(7),
    Some(8),
    Some(0),
    Some(10),
    Some(11),
    Some(0),
];
fn rig() -> Arc<Skeleton> {
    let knee = Vec3::new(0., -0.45, 0.1);
    let ankle = Vec3::new(0., -0.45, -0.1);
    let offsets = [
        Vec3::Y,
        Vec3::new(-0.2, 0., 0.),
        knee,
        ankle,
        Vec3::new(0.2, 0., 0.),
        knee,
        ankle,
        Vec3::new(-0.2, 0.5, 0.),
        Vec3::new(-0.3, 0., -0.05),
        Vec3::new(-0.3, 0., 0.05),
        Vec3::new(0.2, 0.5, 0.),
        Vec3::new(0.3, 0., -0.05),
        Vec3::new(0.3, 0., 0.05),
        Vec3::new(0., 0.7, 0.),
    ];
    Arc::new(
        Skeleton::new(
            PARENTS.to_vec(),
            vec![Mat4::IDENTITY; PARENTS.len()],
            offsets
                .into_iter()
                .map(|translation| LocalPose {
                    translation,
                    ..Default::default()
                })
                .collect(),
        )
        .unwrap(),
    )
}
fn definition() -> Value {
    json!({"pelvis":0,"head":13,"left_hand":[7,8,9],"right_hand":[10,11,12],"left_foot":[1,2,3],"right_foot":[4,5,6]})
}
fn document(params: Value, variables: Value) -> GraphDocument {
    GraphDocument::from_value(json!({"version":1,"kind":"animation","nodes":[
        {"id":"clip","node_type":"clip","params":{"clip":"rest"}},
        {"id":"body","node_type":"humanoid_ik","params":params},
        {"id":"out","node_type":"output"}],
        "edges":[{"from":{"node":"clip","port":"pose"},"to":{"node":"body","port":"input"}},
            {"from":{"node":"body","port":"pose"},"to":{"node":"out","port":"pose"}}],
        "variables":variables}))
    .unwrap()
}
fn player(document: &GraphDocument) -> Result<GraphPlayer> {
    let rig = rig();
    let clips = BTreeMap::from([(
        "rest".into(),
        Arc::new(Clip::new(1., rig.joint_count(), vec![], vec![]).unwrap()),
    )]);
    GraphPlayer::with_skeleton(
        Arc::new(Graph::compile(document).unwrap()),
        rig,
        clips,
        &BTreeMap::new(),
    )
}
fn grounded(max_pelvis: f32) -> GraphPlayer {
    player(&document(
        json!({"definition":definition(),"grounding":{"max_pelvis":max_pelvis,"left_lock":"plant"}}),
        json!([{"name":"plant","type":"bool"}]),
    ))
    .unwrap()
}
/// Skeleton-space position and rotation of a joint.
fn joint(player: &GraphPlayer, index: usize) -> (Vec3, Quat) {
    let (_, rotation, position) =
        rig().global_matrices(player.pose()).unwrap()[index].to_scale_rotation_translation();
    (position, rotation)
}
fn close(a: Vec3, b: Vec3) {
    assert!(a.distance(b) < 3e-3, "{a} != {b}");
}
/// A downward trace onto the surface `height(x)` with `normal`.
fn surface(
    height: impl Fn(f32) -> f32,
    normal: Vec3,
) -> impl Fn(Vec3, Vec3, f32) -> Option<GroundHit> {
    move |origin, direction, length| {
        assert!(direction.distance(-Vec3::Y) < 1e-5);
        let y = height(origin.x);
        (origin.y >= y && origin.y - length <= y).then(|| GroundHit {
            position: Vec3::new(origin.x, y, origin.z),
            normal,
        })
    }
}
#[test]
fn grounding_places_both_feet_on_a_slope_and_lowers_the_pelvis_within_its_limit() {
    let normal = Vec3::new(-0.3, 1., 0.).normalize();
    let ground = surface(|x| 0.3 * x, normal);
    for (limit, drop) in [(0.3, 0.06), (0.03, 0.03)] {
        let mut player = grounded(limit);
        player
            .update_in_world(0.1, Mat4::IDENTITY, Some(&ground))
            .unwrap();
        close(joint(&player, 0).0, Vec3::new(0., 1. - drop, 0.));
        for (ankle, x) in [(3, -0.2), (6, 0.2)] {
            let (position, rotation) = joint(&player, ankle);
            if limit >= 0.06 {
                close(position, Vec3::new(x, 0.3 * x + 0.1, 0.));
            }
            // The sole follows the surface.
            close(rotation * Vec3::Y, normal);
        }
    }
}
#[test]
fn explicit_foot_target_does_not_plant_or_lower_the_pelvis() {
    let mut player = player(&document(
        json!({"definition":definition(),"grounding":{"max_pelvis":0.3,"left_lock":"plant"},
               "goals":{"left_foot":{"position":"at","weight":"lift"}}}),
        json!([{"name":"at","type":"vec3","default":[-0.2,0.4,0.2]},
               {"name":"plant","type":"bool","default":true},
               {"name":"lift","type":"float","default":1}]),
    ))
    .unwrap();
    let stair = surface(|x| if x < 0. { -0.15 } else { 0. }, Vec3::Y);
    player
        .update_in_world(0.1, Mat4::IDENTITY, Some(&stair))
        .unwrap();
    close(joint(&player, 0).0, Vec3::Y);
    close(joint(&player, 3).0, Vec3::new(-0.2, 0.4, 0.2));
    player
        .set_parameters(&BTreeMap::from([("lift".into(), json!(0.))]))
        .unwrap();
    // The ankle is ten centimetres above the surface in this rig's rest pose.
    let level = surface(|_| 0., Vec3::Y);
    player
        .update_in_world(0.1, Mat4::IDENTITY, Some(&level))
        .unwrap();
    close(joint(&player, 3).0, Vec3::new(-0.2, 0.1, 0.));
}

#[test]
fn grounding_places_each_foot_on_its_own_stair_step() {
    let ground = surface(|x| if x < 0. { -0.15 } else { 0.1 }, Vec3::Y);
    let mut player = grounded(0.3);
    player
        .update_in_world(0.1, Mat4::IDENTITY, Some(&ground))
        .unwrap();
    close(joint(&player, 0).0, Vec3::new(0., 0.85, 0.));
    close(joint(&player, 3).0, Vec3::new(-0.2, -0.05, 0.));
    close(joint(&player, 6).0, Vec3::new(0.2, 0.2, 0.));
}
#[test]
fn a_foot_without_a_ground_hit_keeps_its_animated_pose() {
    let ground = |origin: Vec3, _: Vec3, _: f32| {
        (origin.x > 0.).then(|| GroundHit {
            position: Vec3::new(origin.x, 0.1, origin.z),
            normal: Vec3::Y,
        })
    };
    let rest = rig().rest_pose().to_vec();
    let mut player = grounded(0.3);
    player
        .update_in_world(0.1, Mat4::IDENTITY, Some(&ground))
        .unwrap();
    for i in [0, 1, 2, 3] {
        assert_eq!(player.pose()[i], rest[i], "joint {i}");
    }
    close(joint(&player, 6).0, Vec3::new(0.2, 0.2, 0.));
}
#[test]
fn a_planted_foot_stays_fixed_in_world_space_until_released() {
    let ground = surface(|_| 0., Vec3::Y);
    let mut player = grounded(0.3);
    let plant = BTreeMap::from([("plant".into(), json!(true))]);
    player.set_parameters(&plant).unwrap();
    player
        .update_in_world(0.1, Mat4::IDENTITY, Some(&ground))
        .unwrap();
    let planted = joint(&player, 3).0;
    for step in [0.05, 0.1] {
        let world = Mat4::from_translation(Vec3::X * step);
        player.update_in_world(0.1, world, Some(&ground)).unwrap();
        close(world.transform_point3(joint(&player, 3).0), planted);
        // The other foot moves with the owner.
        close(
            world.transform_point3(joint(&player, 6).0),
            Vec3::new(0.2 + step, 0.1, 0.),
        );
    }
    player.set_parameters(&BTreeMap::new()).unwrap();
    let world = Mat4::from_translation(Vec3::X * 0.1);
    player.update_in_world(0.1, world, Some(&ground)).unwrap();
    close(
        world.transform_point3(joint(&player, 3).0),
        planted + Vec3::X * 0.1,
    );
}
#[test]
fn hand_foot_hint_and_gaze_goals_drive_the_named_chains() {
    let goal = |name: &str| json!({"position":format!("{name}_at"),"hint":format!("{name}_hint")});
    let mut left_hand = goal("hand");
    left_hand["rotation"] = json!("hand_turn");
    let mut player = player(&document(
        json!({"definition":definition(),
            "goals":{"left_hand":left_hand,"right_foot":goal("foot")},
            "gaze":{"target":"look"}}),
        json!([
            {"name":"hand_at","type":"vec3","default":[-0.5,1.3,0.3]},
            {"name":"hand_hint","type":"vec3","default":[-0.5,0.5,0]},
            {"name":"hand_turn","type":"vec3","default":[0,0.7,0]},
            {"name":"foot_at","type":"vec3","default":[0.2,0.4,0.2]},
            {"name":"foot_hint","type":"vec3","default":[0.6,0.7,1]},
            {"name":"look","type":"vec3","default":[3,1.7,3]}
        ]),
    ))
    .unwrap();
    player.update(0.1).unwrap();
    let (hand, turn) = joint(&player, 9);
    close(hand, Vec3::new(-0.5, 1.3, 0.3));
    assert!(turn.angle_between(Quat::from_rotation_y(0.7)) < 1e-3);
    // The elbow bends below the arm toward its hint, the knee out toward its own.
    let (shoulder, elbow) = (joint(&player, 7).0, joint(&player, 8).0);
    assert!(elbow.y < (shoulder.y + hand.y) * 0.5 - 0.05);
    close(joint(&player, 6).0, Vec3::new(0.2, 0.4, 0.2));
    assert!(joint(&player, 5).0.x > 0.25);
    let (head, facing) = joint(&player, 13);
    close(
        facing * Vec3::Z,
        (Vec3::new(3., 1.7, 3.) - head).normalize(),
    );
}
#[test]
fn non_finite_goals_and_missing_bones_are_typed_errors_without_pose_changes() {
    let goals = json!({"left_hand":{"position":"at"}});
    let variables = json!([{"name":"at","type":"vec3","default":[-0.5,1.3,0.3]}]);
    let mut good = player(&document(
        json!({"definition":definition(),"goals":goals}),
        variables.clone(),
    ))
    .unwrap();
    let pose = good.pose().to_vec();
    for bad in [json!([1e100, 0, 0]), json!([0, null, 0]), json!([0, 0])] {
        let error = good.set_parameters(&BTreeMap::from([("at".into(), bad)]));
        assert!(matches!(error, Err(Error::Invalid(_))));
    }
    good.update(0.1).unwrap();
    assert_eq!(good.pose(), pose);
    let missing = json!({"pelvis":0,"left_hand":[7,8,99]});
    let document_missing = document(
        json!({"definition":missing,"goals":goals}),
        variables.clone(),
    );
    assert!(matches!(player(&document_missing), Err(Error::Invalid(_))));
    for params in [
        json!({"definition":{"pelvis":0},"goals":goals}),
        json!({"definition":{"left_hand":[7,8,9]},"gaze":{"target":"at"}}),
        json!({"definition":{"tail":[1,2,3]}}),
    ] {
        let errors = Graph::compile(&document(params, variables.clone())).unwrap_err();
        assert_eq!(errors[0].code, "animation.graph.invalid");
    }
}
#[test]
fn grounding_is_off_unless_the_node_enables_it() {
    let traced = Cell::new(false);
    let ground = |origin: Vec3, _: Vec3, _: f32| {
        traced.set(true);
        Some(GroundHit {
            position: origin - Vec3::Y * 2.,
            normal: Vec3::Y,
        })
    };
    let mut player = player(&document(json!({"definition":definition()}), json!([]))).unwrap();
    player
        .update_in_world(0.1, Mat4::IDENTITY, Some(&ground))
        .unwrap();
    assert_eq!(player.pose(), rig().rest_pose());
    assert!(!traced.get());
}
#[test]
fn a_lock_already_set_at_load_is_captured_by_the_first_timed_update() {
    let document = document(
        json!({"definition":definition(),"grounding":{"left_lock":"plant"}}),
        json!([{"name":"plant","type":"bool"}]),
    );
    let rig = rig();
    let clips = BTreeMap::from([(
        "rest".into(),
        Arc::new(Clip::new(1., rig.joint_count(), vec![], vec![]).unwrap()),
    )]);
    let mut player = GraphPlayer::with_skeleton(
        Arc::new(Graph::compile(&document).unwrap()),
        rig,
        clips,
        &BTreeMap::from([("plant".into(), json!(true))]),
    )
    .unwrap();
    // A host applies startup transitions at time zero before it knows the world.
    player.update(0.).unwrap();
    let ground = surface(|_| 0., Vec3::Y);
    let world = Mat4::from_translation(Vec3::X * 100.);
    player.update_in_world(0.1, world, Some(&ground)).unwrap();
    close(
        world.transform_point3(joint(&player, 3).0),
        Vec3::new(99.8, 0.1, 0.),
    );
}
#[test]
fn a_foot_without_a_ground_hit_stays_put_when_the_pelvis_drops() {
    let ground = |origin: Vec3, _: Vec3, _: f32| {
        (origin.x > 0.).then(|| GroundHit {
            position: Vec3::new(origin.x, -0.15, origin.z),
            normal: Vec3::Y,
        })
    };
    let mut player = grounded(0.3);
    player
        .update_in_world(0.1, Mat4::IDENTITY, Some(&ground))
        .unwrap();
    close(joint(&player, 0).0, Vec3::new(0., 0.85, 0.));
    close(joint(&player, 6).0, Vec3::new(0.2, -0.05, 0.));
    close(joint(&player, 3).0, Vec3::new(-0.2, 0.1, 0.));
}
