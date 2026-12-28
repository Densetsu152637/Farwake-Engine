use engine_animation::{graph::*, ik::*, *};
use engine_graph::GraphDocument;
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::Arc};

fn joint(translation: Vec3) -> LocalPose {
    LocalPose {
        translation,
        ..Default::default()
    }
}
fn skeleton(parents: &[Option<usize>], offsets: &[Vec3]) -> Arc<Skeleton> {
    Arc::new(
        Skeleton::new(
            parents.to_vec(),
            vec![Mat4::IDENTITY; parents.len()],
            offsets.iter().map(|&t| joint(t)).collect(),
        )
        .unwrap(),
    )
}
/// A straight chain of `count` joints, one unit apart along X.
fn line(count: usize) -> Arc<Skeleton> {
    let parents: Vec<_> = (0..count).map(|i| i.checked_sub(1)).collect();
    let offsets: Vec<_> = (0..count)
        .map(|i| if i == 0 { Vec3::ZERO } else { Vec3::X })
        .collect();
    skeleton(&parents, &offsets)
}
/// A graph applying `filters` in order to a clip that keeps the rest pose.
fn document(filters: &[Value], variables: Value) -> GraphDocument {
    let mut nodes = vec![json!({"id":"clip","node_type":"clip","params":{"clip":"rest"}})];
    let mut edges = Vec::new();
    let mut from = "clip".to_owned();
    for (i, filter) in filters.iter().enumerate() {
        let id = format!("f{i}");
        let mut node = filter.clone();
        node["id"] = json!(id);
        nodes.push(node);
        edges.push(json!({"from":{"node":from,"port":"pose"},"to":{"node":id,"port":"input"}}));
        from = id;
    }
    nodes.push(json!({"id":"out","node_type":"output"}));
    edges.push(json!({"from":{"node":from,"port":"pose"},"to":{"node":"out","port":"pose"}}));
    GraphDocument::from_value(
        json!({"version":1,"kind":"animation","nodes":nodes,"edges":edges,"variables":variables}),
    )
    .unwrap()
}
fn clips(joints: usize) -> BTreeMap<String, Arc<Clip>> {
    BTreeMap::from([(
        "rest".into(),
        Arc::new(Clip::new(1., joints, vec![], vec![]).unwrap()),
    )])
}
fn player(document: &GraphDocument, rig: &Arc<Skeleton>) -> Result<GraphPlayer> {
    let graph = Arc::new(Graph::compile(document).unwrap());
    GraphPlayer::with_skeleton(
        graph,
        rig.clone(),
        clips(rig.joint_count()),
        &BTreeMap::new(),
    )
}
fn globals(rig: &Skeleton, pose: &[LocalPose]) -> Vec<(Vec3, Quat)> {
    rig.global_matrices(pose)
        .unwrap()
        .into_iter()
        .map(|m| {
            let (_, rotation, position) = m.to_scale_rotation_translation();
            (position, rotation)
        })
        .collect()
}
fn set(player: &mut GraphPlayer, values: Value) {
    let values: BTreeMap<String, Value> = serde_json::from_value(values).unwrap();
    player.set_parameters(&values).unwrap();
    player.update(0.).unwrap();
}
fn close(a: Vec3, b: Vec3) {
    assert!(a.distance(b) < 2e-3, "{a} != {b}");
}
#[test]
fn look_at_turns_head_and_weapon_bones_toward_weighted_targets_within_limits() {
    // 0 is the root, 1 the head above it, 2 a weapon to the side.
    let rig = skeleton(&[None, Some(0), Some(0)], &[Vec3::ZERO, Vec3::Y, Vec3::X]);
    let document = document(
        &[
            json!({"node_type":"look_at","params":{"joint":1,"targets":[{"position":"near"}],"weight":"head"}}),
            json!({"node_type":"look_at","params":{"joint":2,"limit":0.5,"targets":[
                {"position":"near","weight":"first"},{"position":"far","weight":"second"}]}}),
        ],
        json!([
            {"name":"near","type":"vec3","default":[5,1,0]},
            {"name":"far","type":"vec3","default":[-5,1,0]},
            {"name":"head","type":"float","default":1},
            {"name":"first","type":"float","default":1},
            {"name":"second","type":"float","default":0}
        ]),
    );
    let mut player = player(&document, &rig).unwrap();
    let forward =
        |player: &GraphPlayer, joint: usize| globals(&rig, player.pose())[joint].1 * Vec3::Z;
    close(forward(&player, 1), Vec3::X);
    // The weapon stops at its limit of 0.5 radians toward the target.
    let toward = (Vec3::new(5., 1., 0.) - Vec3::X).normalize();
    assert!((forward(&player, 2).angle_between(Vec3::Z) - 0.5).abs() < 1e-3);
    assert!(forward(&player, 2).angle_between(toward) < std::f32::consts::FRAC_PI_2 - 0.4);
    // Half weight turns half way.
    set(&mut player, json!({"head":0.5}));
    assert!(
        (forward(&player, 1).angle_between(Vec3::Z) - std::f32::consts::FRAC_PI_4).abs() < 1e-3
    );
    // Two equally weighted targets aim at their midpoint, straight up from the weapon side.
    set(&mut player, json!({"second":1}));
    let midpoint = (Vec3::new(0., 1., 0.) - Vec3::X).normalize();
    assert!(forward(&player, 2).x < 0.);
    assert!(forward(&player, 2).angle_between(midpoint) < std::f32::consts::FRAC_PI_2 - 0.4);
    // With every weight zero the animated pose is kept.
    set(&mut player, json!({"head":0,"first":0,"second":0}));
    assert_eq!(player.pose()[1].rotation, Quat::IDENTITY);
    assert_eq!(player.pose()[2].rotation, Quat::IDENTITY);
    // A target on the joint itself has no direction and changes nothing.
    set(&mut player, json!({"near":[0,1,0]}));
    assert_eq!(player.pose()[1].rotation, Quat::IDENTITY);
}
#[test]
fn fabrik_and_ccd_reach_a_reachable_target_and_stop_at_the_bound_otherwise() {
    let rig = line(5);
    let chain = [0, 1, 2, 3, 4];
    for solver in [ChainSolver::Fabrik, ChainSolver::Ccd] {
        let settings = ChainSettings::new(solver, 64, 0.01).unwrap();
        let target = Vec3::new(1.5, 2., 0.5);
        let reached = solve_chain(&rig, rig.rest_pose(), &chain, target, settings).unwrap();
        assert!(reached.distance <= 0.01, "{solver:?}: {}", reached.distance);
        assert!(reached.iterations < 64, "{solver:?}");
        close_within(globals(&rig, &reached.pose)[4].0, target, 0.011);
        for pair in globals(&rig, &reached.pose).windows(2) {
            assert!((pair[0].0.distance(pair[1].0) - 1.).abs() < 1e-3);
        }
        let bounded = ChainSettings::new(solver, 5, 0.01).unwrap();
        let far = solve_chain(
            &rig,
            rig.rest_pose(),
            &chain,
            Vec3::new(0., 40., 0.),
            bounded,
        )
        .unwrap();
        assert_eq!(far.iterations, 5, "{solver:?}");
        assert!(far.distance > 30.);
        let name = if solver == ChainSolver::Ccd {
            "ccd"
        } else {
            "fabrik"
        };
        let document = document(
            &[
                json!({"node_type":"chain_ik","params":{"joints":chain,"target":"target","solver":name,"iterations":64}}),
            ],
            json!([{"name":"target","type":"vec3","default":[1.5,2,0.5]}]),
        );
        let player = player(&document, &rig).unwrap();
        close_within(globals(&rig, player.pose())[4].0, target, 0.01);
    }
}
fn close_within(a: Vec3, b: Vec3, tolerance: f32) {
    assert!(a.distance(b) <= tolerance, "{a} != {b}");
}
#[test]
fn twist_distribution_spreads_roll_over_twist_bones() {
    // 0 forearm root, 1 and 2 twist bones, 3 hand.
    let rig = skeleton(
        &[None, Some(0), Some(0), Some(0)],
        &[Vec3::ZERO, Vec3::X * 0.3, Vec3::X * 0.6, Vec3::X],
    );
    let document = document(
        &[
            json!({"node_type":"bone_override","params":{"joint":3,"operation":"set","rotation":"roll"}}),
            json!({"node_type":"twist","params":{"source":3,"joints":[{"joint":1,"fraction":0.25},{"joint":2,"fraction":0.75}]}}),
        ],
        json!([{"name":"roll","type":"vec3","default":[1.2,0,0]}]),
    );
    let player = player(&document, &rig).unwrap();
    for (joint, roll) in [(1, 0.3), (2, 0.9), (3, 1.2)] {
        let expected = Quat::from_rotation_x(roll);
        assert!(
            player.pose()[joint].rotation.angle_between(expected) < 1e-3,
            "{joint}"
        );
    }
}
#[test]
fn position_rotation_and_parent_constraints_blend_weighted_sources() {
    // 0 and 1 are source bones under no parent, 2 is constrained below 3.
    let rig = skeleton(
        &[None, None, Some(3), None],
        &[Vec3::X * 2., Vec3::Y * 4., Vec3::X, Vec3::Z],
    );
    let variables = json!([
        {"name":"at","type":"vec3","default":[0,0,8]},
        {"name":"facing","type":"vec3","default":[0,1,0]},
        {"name":"share","type":"float","default":1}
    ]);
    let position = document(
        &[
            json!({"node_type":"position_constraint","params":{"joint":2,"sources":[
            {"joint":0,"weight":"share"},{"joint":1},{"position":"at","weight":"share"}]}}),
        ],
        variables.clone(),
    );
    let mut player_position = player(&position, &rig).unwrap();
    close(
        globals(&rig, player_position.pose())[2].0,
        Vec3::new(2., 4., 8.) / 3.,
    );
    set(&mut player_position, json!({"share":0}));
    close(globals(&rig, player_position.pose())[2].0, Vec3::Y * 4.);
    let rotation = document(
        &[
            json!({"node_type":"rotation_constraint","params":{"joint":2,"sources":[
            {"joint":0},{"rotation":"facing"}]}}),
        ],
        variables.clone(),
    );
    let turned = player(&rotation, &rig).unwrap();
    assert!(
        globals(&rig, turned.pose())[2]
            .1
            .angle_between(Quat::from_rotation_y(0.5))
            < 1e-3
    );
    close(globals(&rig, turned.pose())[2].0, Vec3::new(1., 0., 1.));
    let parent = document(
        &[
            json!({"node_type":"parent_constraint","params":{"joint":2,"sources":[
            {"position":"at","rotation":"facing","offset":[1,0,0]},
            {"joint":1,"weight":1}]}}),
        ],
        variables,
    );
    let carried = player(&parent, &rig).unwrap();
    let offset = Vec3::new(0., 0., 8.) + Quat::from_rotation_y(1.) * Vec3::X;
    close(
        globals(&rig, carried.pose())[2].0,
        (offset + Vec3::Y * 4.) / 2.,
    );
    assert!(
        globals(&rig, carried.pose())[2]
            .1
            .angle_between(Quat::from_rotation_y(0.5))
            < 1e-3
    );
}
#[test]
fn constraints_apply_to_a_binding_without_a_skeleton() {
    for (node, source) in [
        (
            "position_constraint",
            json!([{"position":"at"},{"position":"other"}]),
        ),
        (
            "rotation_constraint",
            json!([{"rotation":"at"},{"rotation":"other"}]),
        ),
        (
            "parent_constraint",
            json!([{"position":"at","rotation":"at"},{"position":"other","rotation":"other"}]),
        ),
    ] {
        let document = document(
            &[json!({"node_type":node,"params":{"joint":0,"sources":source}})],
            json!([{"name":"at","type":"vec3","default":[0,1,0]},{"name":"other","type":"vec3"}]),
        );
        let graph = Arc::new(Graph::compile(&document).unwrap());
        assert!(!graph.requires_skeleton());
        let player = GraphPlayer::new(graph, vec![LocalPose::default()], clips(1)).unwrap();
        let pose = player.pose()[0];
        if node != "rotation_constraint" {
            close(pose.translation, Vec3::Y * 0.5);
        }
        if node != "position_constraint" {
            assert!(pose.rotation.angle_between(Quat::from_rotation_y(0.5)) < 1e-3);
        }
    }
}
#[test]
fn a_stack_of_constraints_has_runtime_weights_and_weight_zero_keeps_the_pose() {
    let rig = line(4);
    let document = document(
        &[
            json!({"node_type":"chain_ik","params":{"joints":[0,1,2,3],"target":"at","weight":"w"}}),
            json!({"node_type":"look_at","params":{"joint":3,"targets":[{"position":"at"}],"weight":"w"}}),
            json!({"node_type":"position_constraint","params":{"joint":3,"sources":[{"position":"at"}],"weight":"w"}}),
            json!({"node_type":"bone_override","params":{"joint":0,"operation":"offset","translation":"at","weight":"w"}}),
        ],
        json!([{"name":"at","type":"vec3","default":[1,1,0]},{"name":"w","type":"float","default":0}]),
    );
    let mut player = player(&document, &rig).unwrap();
    assert_eq!(player.pose(), rig.rest_pose());
    set(&mut player, json!({"w":1}));
    assert_ne!(player.pose(), rig.rest_pose());
    set(&mut player, json!({"w":0}));
    assert_eq!(player.pose(), rig.rest_pose());
    let before = player.parameters().clone();
    for bad in [json!(2), json!(-0.5), json!(1e100), json!(null)] {
        assert!(
            player
                .set_parameters(&BTreeMap::from([("w".into(), bad)]))
                .is_err()
        );
        assert_eq!(player.parameters(), &before);
    }
}
#[test]
fn invalid_constraint_authoring_is_rejected_with_typed_errors() {
    let variables = json!([
        {"name":"at","type":"vec3"},
        {"name":"w","type":"float","default":1},
        {"name":"big","type":"float","default":2}
    ]);
    let code = |node_type: &str, params: Value| {
        let document = document(
            &[json!({"node_type":node_type,"params":params})],
            variables.clone(),
        );
        Graph::compile(&document).unwrap_err()[0].code.clone()
    };
    let invalid = "animation.graph.invalid";
    let sources = vec![json!({"joint":0}); MAX_CONSTRAINT_SOURCES + 1];
    assert_eq!(
        code("position_constraint", json!({"joint":1,"sources":sources})),
        LIMIT_CODE
    );
    let joints = vec![json!({"joint":0,"fraction":0.5}); MAX_TWIST_JOINTS + 1];
    assert_eq!(
        code("twist", json!({"source":1,"joints":joints})),
        LIMIT_CODE
    );
    assert_eq!(
        code(
            "chain_ik",
            json!({"joints":[0,1],"target":"at","iterations":MAX_CHAIN_ITERATIONS + 1})
        ),
        LIMIT_CODE
    );
    let long: Vec<_> = (0..=MAX_CHAIN_JOINTS).collect();
    assert_eq!(
        code("chain_ik", json!({"joints":long,"target":"at"})),
        LIMIT_CODE
    );
    for (node_type, params) in [
        ("chain_ik", json!({"joints":[0],"target":"at"})),
        ("chain_ik", json!({"joints":[0,0],"target":"at"})),
        (
            "chain_ik",
            json!({"joints":[0,1],"target":"at","iterations":0}),
        ),
        (
            "chain_ik",
            json!({"joints":[0,1],"target":"at","tolerance":0}),
        ),
        (
            "look_at",
            json!({"joint":0,"targets":[{"position":"at"}],"limit":4}),
        ),
        (
            "look_at",
            json!({"joint":0,"targets":[{"position":"at"}],"limit":-1}),
        ),
        (
            "look_at",
            json!({"joint":0,"targets":[{"position":"gone"}]}),
        ),
        ("look_at", json!({"joint":0,"targets":[]})),
        (
            "position_constraint",
            json!({"joint":0,"sources":[{"joint":1,"weight":1.5}]}),
        ),
        (
            "position_constraint",
            json!({"joint":0,"sources":[{"joint":1,"weight":"big"}]}),
        ),
        (
            "position_constraint",
            json!({"joint":0,"sources":[{"joint":1,"weight":1e100}]}),
        ),
        ("bone_override", json!({"joint":0,"operation":"copy"})),
    ] {
        assert_eq!(
            code(node_type, params.clone()),
            invalid,
            "{node_type} {params}"
        );
    }
    // Chains and joints are checked against the bound rig.
    for filter in [
        json!({"node_type":"chain_ik","params":{"joints":[0,2],"target":"at"}}),
        json!({"node_type":"position_constraint","params":{"joint":9,"sources":[{"joint":0}]}}),
        json!({"node_type":"look_at","params":{"joint":0,"targets":[{"joint":9}]}}),
    ] {
        let document = document(&[filter], variables.clone());
        assert!(matches!(
            player(&document, &line(3)),
            Err(Error::Invalid(_))
        ));
    }
    assert!(ChainSettings::new(ChainSolver::Ccd, 1, f32::NAN).is_err());
}
