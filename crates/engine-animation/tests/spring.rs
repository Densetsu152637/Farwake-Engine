use engine_animation::{graph::*, *};
use engine_graph::GraphDocument;
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::Arc};

/// Four joints, each one unit from its parent along `bone`.
fn rig(bone: Vec3) -> Arc<Skeleton> {
    let rest = (0..4)
        .map(|i| LocalPose {
            translation: if i == 0 { Vec3::ZERO } else { bone },
            ..Default::default()
        })
        .collect();
    Arc::new(
        Skeleton::new(
            vec![None, Some(0), Some(1), Some(2)],
            vec![Mat4::IDENTITY; 4],
            rest,
        )
        .unwrap(),
    )
}
/// The root moved by the `at` variable, followed by `node`.
fn document(node: Value) -> GraphDocument {
    let mut follow = node;
    follow["id"] = json!("follow");
    GraphDocument::from_value(json!({"version":1,"kind":"animation","nodes":[
        {"id":"clip","node_type":"clip","params":{"clip":"rest"}},
        {"id":"root","node_type":"bone_override","params":{"joint":0,"operation":"set","translation":"at"}},
        follow,
        {"id":"out","node_type":"output"}],
        "edges":[{"from":{"node":"clip","port":"pose"},"to":{"node":"root","port":"input"}},
            {"from":{"node":"root","port":"pose"},"to":{"node":"follow","port":"input"}},
            {"from":{"node":"follow","port":"pose"},"to":{"node":"out","port":"pose"}}],
        "variables":[{"name":"at","type":"vec3"}]}))
    .unwrap()
}
fn spring(params: Value) -> Value {
    let mut node = json!({"node_type":"spring_chain","params":{"joints":[0,1,2,3]}});
    for (name, value) in params.as_object().unwrap() {
        node["params"][name] = value.clone();
    }
    node
}
fn trail(delay: f32) -> Value {
    json!({"node_type":"trail","params":{"joints":[0,1,2,3],"delay":delay}})
}
fn player(node: Value, rig: &Arc<Skeleton>) -> Result<GraphPlayer> {
    let clips = BTreeMap::from([(
        "rest".into(),
        Arc::new(Clip::new(1., 4, vec![], vec![]).unwrap()),
    )]);
    let graph = Arc::new(Graph::compile(&document(node)).unwrap());
    GraphPlayer::with_skeleton(graph, rig.clone(), clips, &BTreeMap::new())
}
fn move_root(player: &mut GraphPlayer, at: Vec3) {
    player
        .set_parameters(&BTreeMap::from([("at".into(), json!(at.to_array()))]))
        .unwrap();
}
fn points(rig: &Skeleton, player: &GraphPlayer) -> Vec<Vec3> {
    rig.global_matrices(player.pose())
        .unwrap()
        .iter()
        .map(|m| m.transform_point3(Vec3::ZERO))
        .collect()
}
fn lengths_hold(points: &[Vec3]) {
    for pair in points.windows(2) {
        assert!(pair.iter().all(|p| p.is_finite()));
        assert!((pair[0].distance(pair[1]) - 1.).abs() < 1e-3, "{pair:?}");
    }
}
/// Moves the root 2 units per second for half a second, then holds it. Returns how far the
/// tip trailed while moving, its furthest overshoot and its final offset.
fn follow(node: Value) -> (f32, f32, f32) {
    let rig = rig(-Vec3::Y);
    let mut player = player(node, &rig).unwrap();
    player.update(1. / 60.).unwrap();
    let mut lag = 0f32;
    for i in 1..=30 {
        move_root(&mut player, Vec3::X * (i as f32 / 30.));
        player.update(1. / 60.).unwrap();
        lag = lag.max(i as f32 / 30. - points(&rig, &player)[3].x);
    }
    let mut overshoot = 0f32;
    for _ in 0..1200 {
        player.update(1. / 60.).unwrap();
        overshoot = overshoot.max(points(&rig, &player)[3].x - 1.);
        lengths_hold(&points(&rig, &player));
    }
    (lag, overshoot, (points(&rig, &player)[3].x - 1.).abs())
}
#[test]
fn a_spring_chain_lags_its_root_settles_and_overshoots_when_damping_is_low() {
    let (lag, _, rest) = follow(spring(json!({"stiffness":60,"damping":0.1})));
    assert!(lag > 0.1, "{lag}");
    assert!(rest < 0.01, "{rest}");
    let (lag, overshoot, rest) = follow(spring(json!({"stiffness":60,"damping":0.01})));
    assert!(lag > 0.05, "{lag}");
    assert!(overshoot > 0.05, "{overshoot}");
    assert!(rest < 0.01, "{rest}");
}
#[test]
fn splitting_a_straight_spring_does_not_multiply_the_initial_tip_lag() {
    let tip = |bone, joints: &[usize]| {
        let rig = rig(bone);
        let mut player = player(
            spring(json!({"joints":joints,"gravity":[0,0,0],"stiffness":0})),
            &rig,
        )
        .unwrap();
        player.update(1. / 120.).unwrap();
        move_root(&mut player, Vec3::X);
        player.update(1. / 120.).unwrap();
        let pose = points(&rig, &player);
        pose[joints.len() - 1]
    };
    // The same three-unit span starts at rest with no forces in either rig.
    let single = tip(-Vec3::Y * 3., &[0, 1]);
    let split = tip(-Vec3::Y, &[0, 1, 2, 3]);
    assert!(single.distance(split) < 1e-4, "{single} vs {split}");
}
#[test]
fn a_trail_follows_a_moving_root_with_delay_and_converges() {
    let (lag, overshoot, rest) = follow(trail(0.2));
    assert!(lag > 0.2, "{lag}");
    assert!(overshoot < 1e-3, "{overshoot}");
    assert!(rest < 0.01, "{rest}");
}
#[test]
fn spring_constraints_survive_startup_teleport_and_partial_weight() {
    let rig = rig(Vec3::X);
    for weight in [1., 0.25] {
        let mut player = player(
            spring(json!({"weight":weight,"gravity":[0,0,0],
                  "colliders":[{"joint":0,"center":[1,0,0],"radius":0.25}]})),
            &rig,
        )
        .unwrap();
        for x in [0., 0., 100.] {
            move_root(&mut player, Vec3::X * x);
            player.update(1. / 60.).unwrap();
            let pose = points(&rig, &player);
            lengths_hold(&pose);
            assert!(pose[1].distance(Vec3::X * (x + 1.)) >= 0.249, "{pose:?}");
        }
    }
}

#[test]
fn spring_velocity_uses_the_previous_timestep() {
    let rig = rig(Vec3::X);
    let mut player = player(
        spring(json!({"gravity":[0,-50,0],"stiffness":0,"damping":0})),
        &rig,
    )
    .unwrap();
    for _ in 0..3 {
        player.update(1. / 60.).unwrap();
    }
    let moving = points(&rig, &player)[1];
    assert!(moving.y < -0.01);
    player.update(1e-6).unwrap();
    let next = points(&rig, &player)[1];
    assert!(moving.distance(next) < 1e-4, "{moving} -> {next}");
}

#[test]
fn spring_angle_limits_hold_and_joints_stay_out_of_sphere_and_capsule_colliders() {
    let hanging = rig(-Vec3::Y);
    let mut limited = player(
        spring(json!({"stiffness":1,"damping":0.02,"angle_limit":0.3})),
        &hanging,
    )
    .unwrap();
    let mut furthest = 0f32;
    for i in 0..240 {
        move_root(&mut limited, Vec3::X * if i % 40 < 20 { 0.8 } else { -0.8 });
        limited.update(1. / 60.).unwrap();
        for pair in points(&hanging, &limited).windows(2) {
            let angle = (pair[1] - pair[0]).angle_between(-Vec3::Y);
            assert!(angle <= 0.3 + 2e-3, "{angle}");
            furthest = furthest.max(angle);
        }
    }
    assert!(furthest > 0.25, "the limit was never reached: {furthest}");
    // A level chain that falls under gravity onto a sphere and a capsule.
    let level = rig(Vec3::X);
    let sphere = (Vec3::new(1.5, -1., 0.), 0.7);
    let (top, bottom, size) = (Vec3::new(0.4, -1.8, -1.), Vec3::new(0.4, -1.8, 1.), 0.5);
    let mut resting = player(
        spring(json!({"stiffness":0,"damping":0.05,"colliders":[
            {"center":sphere.0.to_array(),"radius":sphere.1},
            {"center":top.to_array(),"end":bottom.to_array(),"radius":size}]})),
        &level,
    )
    .unwrap();
    for _ in 0..600 {
        resting.update(1. / 60.).unwrap();
        let joints = points(&level, &resting);
        lengths_hold(&joints);
        for joint in &joints[1..] {
            assert!(joint.distance(sphere.0) >= sphere.1 - 2e-3, "{joint}");
            let nearest = Vec3::new(top.x, top.y, joint.z.clamp(top.z, bottom.z));
            assert!(joint.distance(nearest) >= size - 2e-3, "{joint}");
        }
    }
}
#[test]
fn follow_chains_are_deterministic_and_survive_large_steps_and_teleports() {
    for node in [spring(json!({"damping":0.02})), trail(0.3)] {
        let hanging = rig(-Vec3::Y);
        let run = || {
            let mut player = player(node.clone(), &hanging).unwrap();
            let mut poses = Vec::new();
            for (i, dt) in [0.016, 0.016, 60., 0.3, 0.016, 0.016]
                .into_iter()
                .enumerate()
            {
                move_root(&mut player, Vec3::X * (i as f32 * 0.4));
                player.update(dt).unwrap();
                poses.push(player.pose().to_vec());
                lengths_hold(&points(&hanging, &player));
            }
            // A teleport restarts the chain at its animated shape.
            move_root(&mut player, Vec3::X * 1000.);
            player.update(0.016).unwrap();
            lengths_hold(&points(&hanging, &player));
            assert!(points(&hanging, &player)[3].distance(Vec3::new(1000., -3., 0.)) < 1e-3);
            poses.push(player.pose().to_vec());
            poses
        };
        assert_eq!(run(), run());
    }
}
#[test]
fn a_spring_chain_reacts_to_the_world_motion_of_its_owner() {
    let hanging = rig(-Vec3::Y);
    let mut player = player(spring(json!({})), &hanging).unwrap();
    player
        .update_in_world(1. / 60., Mat4::IDENTITY, None)
        .unwrap();
    let world = Mat4::from_translation(Vec3::X * 0.3);
    player.update_in_world(1. / 60., world, None).unwrap();
    assert!(world.transform_point3(points(&hanging, &player)[3]).x < 0.2);
}
#[test]
fn follow_chain_bones_parameters_and_counts_are_checked_when_the_graph_loads() {
    let code = |node: Value| Graph::compile(&document(node)).unwrap_err()[0].code.clone();
    for params in [
        json!({"stiffness":-1}),
        json!({"stiffness":1001}),
        json!({"damping":2}),
        json!({"damping":1e100}),
        json!({"angle_limit":4}),
        json!({"radius":-1}),
        json!({"gravity":[0,2000,0]}),
        json!({"joints":[0]}),
        json!({"colliders":[{"center":[0,0,0],"radius":-1}]}),
    ] {
        assert_eq!(
            code(spring(params.clone())),
            "animation.graph.invalid",
            "{params}"
        );
    }
    assert_eq!(code(trail(-1.)), "animation.graph.invalid");
    let long: Vec<_> = (0..=MAX_SPRING_JOINTS).collect();
    assert_eq!(code(spring(json!({"joints":long}))), LIMIT_CODE);
    let many = vec![json!({"center":[0,0,0],"radius":1}); MAX_SPRING_COLLIDERS + 1];
    assert_eq!(code(spring(json!({"colliders":many}))), LIMIT_CODE);
    for params in [
        json!({"joints":[0,9]}),
        json!({"joints":[0,2]}),
        json!({"colliders":[{"joint":9,"center":[0,0,0],"radius":1}]}),
    ] {
        let loaded = player(spring(params), &rig(-Vec3::Y));
        assert!(matches!(loaded, Err(Error::Invalid(_))));
    }
}
#[test]
fn a_joint_wedged_between_two_overlapping_colliders_stays_outside_both() {
    // A level chain whose first joint swings down into the V of two spheres.
    let level = rig(Vec3::X);
    let spheres = [-0.5, 0.5].map(|z| Vec3::new(0.5, -1.198, z));
    let radius = 0.6;
    let mut wedged = player(
        spring(
            json!({"stiffness":0,"damping":0.05,"gravity":[0,-40,0],"colliders":[
            {"center":spheres[0].to_array(),"radius":radius},
            {"center":spheres[1].to_array(),"radius":radius}]}),
        ),
        &level,
    )
    .unwrap();
    for update in 0..600 {
        wedged.update(1. / 60.).unwrap();
        let joints = points(&level, &wedged);
        lengths_hold(&joints);
        for joint in &joints[1..] {
            for center in spheres {
                assert!(
                    joint.distance(center) >= radius - 2e-3,
                    "update {update}: {joint} is inside {center}"
                );
            }
        }
    }
}

#[test]
fn two_opposing_contacts_escape_their_plane_after_blending_and_teleporting() {
    let skeleton = rig(Vec3::X);
    for sign in [1., -1.] {
        let offsets = [sign, -sign].map(|s| Vec3::new(1., s * 0.17, 0.));
        let colliders = offsets.map(|c| json!({"joint":0,"center":c.to_array(),"radius":0.25}));
        for weight in [1., 0.25] {
            let mut player = player(
                spring(json!({"colliders":colliders,"weight":weight,
                "angle_limit":0.4,"gravity":[0,0,0]})),
                &skeleton,
            )
            .unwrap();
            for x in [0., 0., 0., 100., 100.] {
                move_root(&mut player, Vec3::X * x);
                player.update(1. / 60.).unwrap();
                let pose = points(&skeleton, &player);
                lengths_hold(&pose);
                let tip = pose[1] - pose[0];
                for center in offsets {
                    assert!(tip.distance(center) >= 0.249, "{weight}, {tip}, {center}");
                }
                assert!(tip.angle_between(Vec3::X) <= 0.401, "{tip}");
            }
        }
    }
}

#[test]
fn invalid_origin_shifts_leave_follow_chain_memory_intact() {
    let rig = rig(Vec3::X);
    let mut control = player(spring(json!({})), &rig).unwrap();
    let mut subject = player(spring(json!({})), &rig).unwrap();
    for _ in 0..4 {
        control.update(0.02).unwrap();
        subject.update(0.02).unwrap();
    }
    for invalid in [f64::NAN, f64::INFINITY, f64::MAX] {
        assert!(subject.shift_world_origin([0., invalid, 0.]).is_err());
    }
    control.update(0.02).unwrap();
    subject.update(0.02).unwrap();
    assert_eq!(subject.pose(), control.pose());
}
