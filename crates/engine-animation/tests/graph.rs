use engine_animation::{graph::*, *};
use engine_graph::GraphDocument;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};
fn doc(nodes: Value, edges: Value, variables: Value) -> GraphDocument {
    GraphDocument::from_value(
        json!({"version":1,"kind":"animation","nodes":nodes,"edges":edges,"variables":variables}),
    )
    .unwrap()
}
fn edge(source: &str, target: &str, port: &str) -> Value {
    json!({"from":{"node":source,"port":"pose"},"to":{"node":target,"port":port}})
}
fn clip(value: f32) -> Arc<Clip> {
    Arc::new(
        Clip::new(
            1.,
            1,
            vec![Track {
                joint: 0,
                translation: Some(
                    VectorTrack::new(
                        vec![0., 1.],
                        vec![Vec3::X * value, Vec3::X * (value + 1.)],
                        Interpolation::Linear,
                    )
                    .unwrap(),
                ),
                rotation: None,
                scale: None,
            }],
            vec![ClipEvent {
                time: 0.25,
                name: format!("event{value}"),
            }],
        )
        .unwrap(),
    )
}
fn new_player(document: &GraphDocument) -> GraphPlayer {
    GraphPlayer::new(
        Arc::new(Graph::compile(document).unwrap()),
        vec![LocalPose::default()],
        BTreeMap::from([
            ("a".into(), clip(0.)),
            ("b".into(), clip(10.)),
            ("c".into(), clip(20.)),
        ]),
    )
    .unwrap()
}
fn approx(a: f32, b: f32) {
    assert!((a - b).abs() < 1e-4, "{a} != {b}");
}
#[test]
fn spaces_interpolate_boundaries_clamp_and_reject_degenerate_authored_data() {
    let space = BlendSpace1D::new(vec![-f32::MAX, 0., f32::MAX]).unwrap();
    assert_eq!(space.weights(-f32::MAX).unwrap(), vec![1., 0., 0.]);
    assert_eq!(space.weights(f32::MAX).unwrap(), vec![0., 0., 1.]);
    assert_eq!(space.weights(0.).unwrap(), vec![0., 1., 0.]);
    assert!(space.weights(f32::NAN).is_err());
    assert!(BlendSpace1D::new(vec![0., 0.]).is_err());
    assert!(BlendSpace1D::new(vec![1., 0.]).is_err());
    let space = BlendSpace2D::new(vec![[0., 0.], [1., 0.], [0., 1.]], vec![[0, 1, 2]]).unwrap();
    assert_eq!(space.weights([0., 0.]).unwrap(), vec![1., 0., 0.]);
    assert_eq!(space.weights([0.25, 0.5]).unwrap(), vec![0.25, 0.25, 0.5]);
    assert_eq!(space.weights([2., 2.]).unwrap(), vec![0., 0.5, 0.5]);
    assert_eq!(space.weights([-2., 0.]).unwrap(), vec![1., 0., 0.]);
    assert!(BlendSpace2D::new(vec![[0., 0.], [1., 0.], [2., 0.]], vec![[0, 1, 2]]).is_err());
    assert!(BlendSpace2D::new(vec![[0., 0.], [0., 0.], [1., 1.]], vec![[0, 1, 2]]).is_err());
    assert!(BlendSpace2D::new(vec![[0., 0.], [1., 0.], [0., 1.]], vec![[0, 1, 3]]).is_err());
    assert!(
        BlendSpace2D::new(
            vec![[0., 0.], [1., 0.], [0., 1.]],
            vec![[0, 1, 2], [2, 1, 0]]
        )
        .is_err()
    );
}
#[test]
fn graph_blend_spaces_drive_real_pose_and_only_contributing_clip_events() {
    let mut document = doc(
        json!([
            {"id":"a","node_type":"clip","params":{"clip":"a"}},
            {"id":"b","node_type":"clip","params":{"clip":"b"}},
            {"id":"c","node_type":"clip","params":{"clip":"c"}},
            {"id":"mix","node_type":"blend2d","params":{"x":"x","y":"y","positions":[[0,0],[1,0],[0,1]],"triangles":[[0,1,2]]}},
            {"id":"out","node_type":"output"}
        ]),
        json!([
            edge("a", "mix", "samples"),
            edge("b", "mix", "samples"),
            edge("c", "mix", "samples"),
            edge("mix", "out", "pose")
        ]),
        json!([{"name":"x","type":"float","default":0.25},{"name":"y","type":"float","default":0.5}]),
    );
    let mut player = new_player(&document);
    approx(player.pose()[0].translation.x, 12.5);
    let events = player.update(0.25).unwrap();
    assert_eq!(events.len(), 3);
    approx(player.pose()[0].translation.x, 12.75);
    player
        .set_parameters(&BTreeMap::from([
            ("x".into(), json!(1.)),
            ("y".into(), json!(0.)),
        ]))
        .unwrap();
    player.update(0.).unwrap();
    approx(player.pose()[0].translation.x, 10.25);
    let defaults = player.parameters().clone();
    assert!(
        player
            .set_parameters(&BTreeMap::from([("x".into(), json!(true))]))
            .is_err()
    );
    assert_eq!(player.parameters(), &defaults);
    assert!(
        player
            .set_parameters(&BTreeMap::from([("missing".into(), json!(1.))]))
            .is_err()
    );
    document.nodes.retain(|n| n.id.as_str() != "c");
    document.edges.retain(|e| e.from.node.as_str() != "c");
    document.nodes[2].node_type = "blend1d".into();
    document.nodes[2].params =
        serde_json::from_value(json!({"parameter":"x","positions":[0,2]})).unwrap();
    let mut one = new_player(&document);
    approx(one.pose()[0].translation.x, 1.25);
    one.set_parameters(&BTreeMap::from([("x".into(), json!(0.))]))
        .unwrap();
    let events = one.update(0.25).unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].clip, "a");
}
#[test]
fn machine_prioritizes_authored_transitions_and_interrupts_without_pose_jumps() {
    let document = doc(
        json!([
            {"id":"a","node_type":"clip","params":{"clip":"a","speed":0}},
            {"id":"b","node_type":"clip","params":{"clip":"b","speed":0}},
            {"id":"c","node_type":"clip","params":{"clip":"c","speed":0}},
            {"id":"machine","node_type":"state_machine","params":{"states":["idle","walk","run"],"initial":"idle","transitions":[
                {"from":"idle","to":"walk","parameter":"go","op":"eq","value":true,"duration":1},
                {"from":"idle","to":"run","parameter":"go","op":"eq","value":true,"duration":0},
                {"from":"walk","to":"idle","parameter":"go","op":"eq","value":false,"duration":1}]}},
            {"id":"out","node_type":"output"}
        ]),
        json!([
            edge("a", "machine", "states"),
            edge("b", "machine", "states"),
            edge("c", "machine", "states"),
            edge("machine", "out", "pose")
        ]),
        json!([{"name":"go","type":"bool","default":false}]),
    );
    let mut player = new_player(&document);
    approx(player.pose()[0].translation.x, 0.);
    player
        .set_parameters(&BTreeMap::from([("go".into(), json!(true))]))
        .unwrap();
    player.update(0.).unwrap();
    approx(player.pose()[0].translation.x, 0.);
    player.update(0.25).unwrap();
    approx(player.pose()[0].translation.x, 2.5);
    player.set_parameters(&BTreeMap::new()).unwrap();
    player.update(0.).unwrap();
    approx(player.pose()[0].translation.x, 2.5);
    player.update(0.25).unwrap();
    approx(player.pose()[0].translation.x, 1.875);
    player.update(1.).unwrap();
    approx(player.pose()[0].translation.x, 0.);
}
#[test]
fn compiler_and_shared_validator_reject_bad_topology_and_semantics() {
    let mut document = doc(
        json!([{"id":"a","node_type":"clip","params":{"clip":"a"}},{"id":"out","node_type":"output"}]),
        json!([edge("a", "out", "pose")]),
        json!([]),
    );
    assert!(Graph::compile(&document).is_ok());
    document.nodes.push(document.nodes[0].clone());
    assert!(
        !engine_graph::validate(&document, &kind(), engine_graph::Strictness::Complete).is_empty()
    );
    document.nodes.pop();
    document.nodes[0].params.insert("clip".into(), json!(""));
    let errors = engine_graph::validate(&document, &kind(), engine_graph::Strictness::Complete);
    assert_eq!(errors[0].code, "animation.graph.invalid");
    document.nodes[0].params.insert("clip".into(), json!("a"));
    document.edges.clear();
    assert!(Graph::compile(&document).is_err());
    document
        .edges
        .push(serde_json::from_value(edge("a", "out", "pose")).unwrap());
    document.nodes.push(
        serde_json::from_value(json!({"id":"dead","node_type":"clip","params":{"clip":"b"}}))
            .unwrap(),
    );
    assert!(
        Graph::compile(&document).unwrap_err()[0]
            .message
            .contains("contribute")
    );
}
#[test]
fn invalid_clock_and_event_overflow_leave_pose_and_time_unchanged() {
    let document = doc(
        json!([{"id":"a","node_type":"clip","params":{"clip":"a"}},{"id":"out","node_type":"output"}]),
        json!([edge("a", "out", "pose")]),
        json!([]),
    );
    let tiny = Arc::new(
        Clip::new(
            0.001,
            1,
            vec![],
            vec![ClipEvent {
                time: 0.,
                name: "loop".into(),
            }],
        )
        .unwrap(),
    );
    let graph = Arc::new(Graph::compile(&document).unwrap());
    assert!(matches!(
        GraphPlayer::new(graph.clone(), vec![LocalPose::default()], BTreeMap::new()),
        Err(Error::Missing(_))
    ));
    let mut player = GraphPlayer::new(
        graph,
        vec![LocalPose::default()],
        BTreeMap::from([("a".into(), tiny)]),
    )
    .unwrap();
    // 60 s over a 1 ms loop spans more than 1024 cycles: an invalid event interval.
    assert!(matches!(player.update(60.), Err(Error::Invalid(_))));
    assert_eq!(player.pose(), &[LocalPose::default()]);
    assert!(player.update(f32::NAN).is_err());
    assert_eq!(player.update(0.001).unwrap().len(), 1);
}
#[test]
fn shared_pose_sources_blend_once_and_cycles_are_rejected() {
    let mut document = doc(
        json!([
            {"id":"a","node_type":"clip","params":{"clip":"a"}},
            {"id":"mix","node_type":"blend","params":{"parameter":"weight"}},
            {"id":"out","node_type":"output"}
        ]),
        json!([
            edge("a", "mix", "a"),
            edge("a", "mix", "b"),
            edge("mix", "out", "pose")
        ]),
        json!([{"name":"weight","type":"float","default":0.5}]),
    );
    let mut player = new_player(&document);
    assert_eq!(player.update(0.25).unwrap().len(), 1);
    approx(player.pose()[0].translation.x, 0.25);
    document.edges[0] = serde_json::from_value(edge("mix", "mix", "a")).unwrap();
    assert!(
        Graph::compile(&document)
            .unwrap_err()
            .iter()
            .any(|d| d.code == "graph.cycle")
    );
}
#[test]
fn malformed_machine_conditions_and_huge_float_parameters_are_diagnostics() {
    let mut document = doc(
        json!([
            {"id":"a","node_type":"clip","params":{"clip":"a"}},
            {"id":"b","node_type":"clip","params":{"clip":"b"}},
            {"id":"machine","node_type":"state_machine","params":{"states":["idle","walk"],"initial":"idle","transitions":[{"from":"idle","to":"walk","parameter":"go","op":"gt","value":true,"duration":1}]}},
            {"id":"out","node_type":"output"}
        ]),
        json!([
            edge("a", "machine", "states"),
            edge("b", "machine", "states"),
            edge("machine", "out", "pose")
        ]),
        json!([{"name":"go","type":"bool","default":false}]),
    );
    assert_eq!(
        Graph::compile(&document).unwrap_err()[0].code,
        "animation.graph.invalid"
    );
    document.nodes[2].params.get_mut("transitions").unwrap()[0]["op"] = json!("eq");
    assert!(Graph::compile(&document).is_ok());
    document.variables.push(
        serde_json::from_value(json!({"name":"huge","type":"float","default":1e100})).unwrap(),
    );
    assert_eq!(
        Graph::compile(&document).unwrap_err()[0].path,
        "/variables/huge"
    );
}
#[test]
fn ik_graph_requires_an_explicit_rig_and_rejects_bad_controls_atomically() {
    let document = doc(
        json!([
            {"id":"clip","node_type":"clip","params":{"clip":"rest"}},
            {"id":"ik","node_type":"ik_two_bone","params":{"root":0,"mid":1,"end":2,"target":"target","pole":"pole","weight":"weight"}},
            {"id":"out","node_type":"output"}
        ]),
        json!([edge("clip", "ik", "input"), edge("ik", "out", "pose")]),
        json!([
            {"name":"target","type":"vec3","default":[1,1,0]},
            {"name":"pole","type":"vec3","default":[0,2,0]},
            {"name":"weight","type":"float","default":0}
        ]),
    );
    let graph = Arc::new(Graph::compile(&document).unwrap());
    assert!(graph.requires_skeleton());
    let rest = vec![
        LocalPose::default(),
        LocalPose {
            translation: Vec3::X,
            ..Default::default()
        },
        LocalPose {
            translation: Vec3::X,
            ..Default::default()
        },
    ];
    let skeleton = Arc::new(
        Skeleton::new(
            vec![None, Some(0), Some(1)],
            vec![Mat4::IDENTITY; 3],
            rest.clone(),
        )
        .unwrap(),
    );
    let clip = Arc::new(
        Clip::new(
            1.,
            3,
            vec![Track {
                joint: 0,
                translation: Some(
                    VectorTrack::new(
                        vec![0., 1.],
                        vec![Vec3::ZERO, Vec3::X],
                        Interpolation::Linear,
                    )
                    .unwrap(),
                ),
                rotation: None,
                scale: None,
            }],
            vec![],
        )
        .unwrap(),
    );
    let clips = BTreeMap::from([("rest".into(), clip)]);
    assert!(GraphPlayer::new(graph.clone(), rest, clips.clone()).is_err());
    let mut player =
        GraphPlayer::with_skeleton(graph, skeleton.clone(), clips, &BTreeMap::new()).unwrap();
    player
        .set_parameters(&BTreeMap::from([("weight".into(), json!(1.))]))
        .unwrap();
    player.update(0.).unwrap();
    let globals = skeleton.global_matrices(player.pose()).unwrap();
    assert!(
        globals[2]
            .transform_point3(Vec3::ZERO)
            .distance(Vec3::new(1., 1., 0.))
            < 3e-4
    );
    let previous = player.parameters().clone();
    for overrides in [
        BTreeMap::from([("weight".into(), json!(2.))]),
        BTreeMap::from([("target".into(), json!([1, 2]))]),
        BTreeMap::from([("target".into(), json!([1, 2, null]))]),
        BTreeMap::from([("target".into(), json!([1e100, 0, 0]))]),
    ] {
        assert!(player.set_parameters(&overrides).is_err());
        assert_eq!(player.parameters(), &previous);
    }
    player.set_parameters(&BTreeMap::new()).unwrap();
    player.update(0.1).unwrap();
    let before = player.pose().to_vec();
    player
        .set_parameters(&BTreeMap::from([
            ("weight".into(), json!(1.)),
            ("target".into(), json!([1, 0, 0])),
            ("pole".into(), json!([2, 0, 0])),
        ]))
        .unwrap();
    assert!(player.update(0.1).is_err());
    assert_eq!(player.pose(), before);
    player.set_parameters(&BTreeMap::new()).unwrap();
    player.update(0.1).unwrap();
    assert!((player.pose()[0].translation.x - 0.2).abs() < 1e-5);
}
#[test]
fn ik_construction_evaluates_effective_initial_controls_not_unused_defaults() {
    let document = doc(
        json!([
            {"id":"clip","node_type":"clip","params":{"clip":"rest"}},
            {"id":"ik","node_type":"ik_two_bone","params":{"root":0,"mid":1,"end":2,"target":"target","pole":"pole","weight":"weight"}},
            {"id":"out","node_type":"output"}
        ]),
        json!([edge("clip", "ik", "input"), edge("ik", "out", "pose")]),
        json!([
            {"name":"target","type":"vec3"},{"name":"pole","type":"vec3"},{"name":"weight","type":"float","default":1}
        ]),
    );
    let graph = Arc::new(Graph::compile(&document).unwrap());
    let skeleton = Arc::new(
        Skeleton::new(
            vec![None, Some(0), Some(1)],
            vec![Mat4::IDENTITY; 3],
            vec![
                LocalPose::default(),
                LocalPose {
                    translation: Vec3::X,
                    ..Default::default()
                },
                LocalPose {
                    translation: Vec3::X,
                    ..Default::default()
                },
            ],
        )
        .unwrap(),
    );
    let clips = BTreeMap::from([(
        "rest".into(),
        Arc::new(Clip::new(1., 3, vec![], vec![]).unwrap()),
    )]);
    assert!(
        GraphPlayer::with_skeleton(
            graph.clone(),
            skeleton.clone(),
            clips.clone(),
            &BTreeMap::new()
        )
        .is_err()
    );
    let mut parameters = BTreeMap::from([
        ("target".into(), json!([1, 1, 0])),
        ("pole".into(), json!([0, 2, 0])),
    ]);
    let player =
        GraphPlayer::with_skeleton(graph.clone(), skeleton.clone(), clips.clone(), &parameters)
            .unwrap();
    assert!(
        skeleton.global_matrices(player.pose()).unwrap()[2]
            .transform_point3(Vec3::ZERO)
            .distance(Vec3::new(1., 1., 0.))
            < 3e-4
    );
    parameters.insert("pole".into(), json!([2, 2, 0]));
    assert!(GraphPlayer::with_skeleton(graph, skeleton, clips, &parameters).is_err());
}
#[test]
fn flat_graph_initial_overrides_are_applied_before_pose_validation() {
    let document = doc(
        json!([
            {"id":"a","node_type":"clip","params":{"clip":"a"}},
            {"id":"b","node_type":"clip","params":{"clip":"b"}},
            {"id":"mix","node_type":"blend","params":{"parameter":"weight"}},
            {"id":"out","node_type":"output"}
        ]),
        json!([
            edge("a", "mix", "a"),
            edge("b", "mix", "b"),
            edge("mix", "out", "pose")
        ]),
        json!([{"name":"weight","type":"float","default":0.5}]),
    );
    let graph = Arc::new(Graph::compile(&document).unwrap());
    let clips = [("a", Vec3::ONE), ("b", Vec3::NEG_ONE)]
        .into_iter()
        .map(|(id, scale)| {
            (
                id.to_owned(),
                Arc::new(
                    Clip::new(
                        1.,
                        1,
                        vec![Track {
                            joint: 0,
                            translation: None,
                            rotation: None,
                            scale: Some(
                                VectorTrack::new(vec![0.], vec![scale], Interpolation::Linear)
                                    .unwrap(),
                            ),
                        }],
                        vec![],
                    )
                    .unwrap(),
                ),
            )
        })
        .collect::<BTreeMap<_, _>>();
    assert!(GraphPlayer::new(graph.clone(), vec![LocalPose::default()], clips.clone()).is_err());
    let player = GraphPlayer::with_parameters(
        graph,
        vec![LocalPose::default()],
        clips,
        &BTreeMap::from([("weight".into(), json!(0.))]),
    )
    .unwrap();
    assert_eq!(player.pose()[0].scale, Vec3::ONE);
}

/// Three states `idle`, `walk`, `hurt` playing clips a, b, c, frozen unless `speed` says otherwise.
fn machine(speed: f32, looping: bool, transitions: Value, variables: Value) -> GraphDocument {
    let state = |id: &str| json!({"id":id,"node_type":"clip","params":{"clip":id,"speed":speed,"looping":looping}});
    doc(
        json!([
            state("a"),
            state("b"),
            state("c"),
            {"id":"machine","node_type":"state_machine","params":{"states":["idle","walk","hurt"],"initial":"idle","transitions":transitions}},
            {"id":"out","node_type":"output"}
        ]),
        json!([
            edge("a", "machine", "states"),
            edge("b", "machine", "states"),
            edge("c", "machine", "states"),
            edge("machine", "out", "pose")
        ]),
        variables,
    )
}
fn set(player: &mut GraphPlayer, values: Value) {
    let values: BTreeMap<String, Value> = serde_json::from_value(values).unwrap();
    player.set_parameters(&values).unwrap();
}
fn x(player: &GraphPlayer) -> f32 {
    player.pose()[0].translation.x
}
#[test]
fn compound_transition_conditions_combine_all_any_and_not() {
    let document = machine(
        0.,
        true,
        json!([{"from":"idle","to":"walk","duration":0,"condition":{"all":[
            {"parameter":"speed","op":"gt","value":1},
            {"any":[{"parameter":"grounded","op":"eq","value":true},{"parameter":"speed","op":"ge","value":9}]},
            {"not":{"parameter":"stunned","op":"eq","value":true}}
        ]}}]),
        json!([{"name":"speed","type":"float"},{"name":"grounded","type":"bool"},{"name":"stunned","type":"bool"}]),
    );
    for (values, expected) in [
        (json!({"speed":0.5,"grounded":true}), 0.),
        (json!({"speed":2}), 0.),
        (json!({"speed":2,"grounded":true,"stunned":true}), 0.),
        (json!({"speed":2,"grounded":true}), 10.),
        (json!({"speed":9}), 10.),
    ] {
        let mut player = new_player(&document);
        set(&mut player, values.clone());
        player.update(0.).unwrap();
        assert_eq!(x(&player), expected, "{values}");
    }
}
#[test]
fn transition_exit_time_waits_for_seconds_in_the_source_state() {
    let document = machine(
        0.,
        true,
        json!([{"from":"idle","to":"walk","duration":0,"exit_time":0.5}]),
        json!([]),
    );
    let mut player = new_player(&document);
    for expected in [0., 0., 10.] {
        player.update(0.25).unwrap();
        assert_eq!(x(&player), expected);
    }
}
#[test]
fn clip_finished_condition_leaves_a_state_after_its_clip_ends() {
    let document = machine(
        1.,
        false,
        json!([{"from":"idle","to":"walk","duration":0,"condition":{"clip_finished":true}}]),
        json!([]),
    );
    let mut player = new_player(&document);
    player.update(0.5).unwrap();
    approx(x(&player), 0.5);
    player.update(0.5).unwrap();
    approx(x(&player), 1.);
    player.update(0.).unwrap();
    approx(x(&player), 11.);
    let looping = machine(
        1.,
        true,
        json!([{"from":"idle","to":"walk","duration":0,"condition":{"clip_finished":true}}]),
        json!([]),
    );
    let mut player = new_player(&looping);
    for _ in 0..4 {
        player.update(0.75).unwrap();
    }
    assert!(x(&player) < 2.);
}
#[test]
fn any_state_transitions_apply_from_every_other_state() {
    let document = machine(
        0.,
        true,
        json!([
            {"from":"*","to":"hurt","duration":0,"parameter":"hit","op":"eq","value":true},
            {"from":"idle","to":"walk","duration":0,"parameter":"go","op":"eq","value":true}
        ]),
        json!([{"name":"hit","type":"bool"},{"name":"go","type":"bool"}]),
    );
    for walking in [false, true] {
        let mut player = new_player(&document);
        set(&mut player, json!({"go":walking}));
        player.update(0.).unwrap();
        assert_eq!(x(&player), if walking { 10. } else { 0. });
        set(&mut player, json!({"go":walking,"hit":true}));
        player.update(0.).unwrap();
        assert_eq!(x(&player), 20.);
        // The state itself is not re-entered while the condition stays true.
        player.update(0.1).unwrap();
        assert_eq!(x(&player), 20.);
    }
}
#[test]
fn a_short_circuited_trigger_remains_available_for_the_next_transition() {
    let document = machine(
        0.,
        true,
        json!([
            {"from":"idle","to":"walk","duration":0,"condition":{"any":[
                {"parameter":"ready","op":"eq","value":true},
                {"all":[{"parameter":"ready","op":"eq","value":false},{"trigger":"jump"}]}
            ]}},
            {"from":"walk","to":"hurt","duration":0,"condition":{"trigger":"jump"}}
        ]),
        json!([{"name":"jump","type":"bool"},{"name":"ready","type":"bool"}]),
    );
    let mut player = new_player(&document);
    set(&mut player, json!({"ready":true,"jump":true}));
    player.update(0.1).unwrap();
    assert_eq!(x(&player), 10.);
    assert!(player.consumed_triggers().is_empty());
    assert_eq!(player.parameters()["jump"], json!(true));
    player.update(0.1).unwrap();
    assert_eq!(x(&player), 20.);
    assert!(player.consumed_triggers().contains("jump"));
}

#[test]
fn triggers_are_consumed_by_the_transition_that_reads_them() {
    let document = machine(
        0.,
        true,
        json!([
            {"from":"idle","to":"walk","duration":0,"condition":{"trigger":"jump"}},
            {"from":"walk","to":"idle","duration":0,"exit_time":0.25}
        ]),
        json!([{"name":"jump","type":"bool"}]),
    );
    let mut player = new_player(&document);
    set(&mut player, json!({"jump":true}));
    player.update(0.25).unwrap();
    assert_eq!(x(&player), 10.);
    assert!(player.consumed_triggers().contains("jump"));
    assert_eq!(player.parameters()["jump"], json!(false));
    player.update(0.25).unwrap();
    assert_eq!(x(&player), 0.);
    player.update(0.25).unwrap();
    assert_eq!(x(&player), 0.);
    assert!(player.consumed_triggers().is_empty());
}
#[test]
fn restart_on_entry_rewinds_the_target_state_clip() {
    for restart in [false, true] {
        let document = machine(
            1.,
            true,
            json!([{"from":"idle","to":"walk","duration":0,"restart":restart,"parameter":"go","op":"eq","value":true}]),
            json!([{"name":"go","type":"bool"}]),
        );
        let mut player = new_player(&document);
        player.update(0.25).unwrap();
        set(&mut player, json!({"go":true}));
        player.update(0.125).unwrap();
        approx(x(&player), if restart { 10. } else { 10.375 });
        let events = player.update(0.25).unwrap();
        approx(x(&player), if restart { 10.25 } else { 10.625 });
        assert_eq!(events.len(), usize::from(restart));
    }
}
#[test]
fn transition_blends_over_its_duration_with_the_chosen_curve() {
    for (curve, quarter, half) in [
        (None, 2.5, 5.),
        (Some("linear"), 2.5, 5.),
        (Some("ease_in"), 0.625, 2.5),
        (Some("ease_out"), 4.375, 7.5),
        (Some("ease_in_out"), 1.5625, 5.),
    ] {
        let mut transition =
            json!({"from":"idle","to":"walk","duration":2,"parameter":"go","op":"eq","value":true});
        if let Some(curve) = curve {
            transition["curve"] = json!(curve);
        }
        let document = machine(
            0.,
            true,
            json!([transition]),
            json!([{"name":"go","type":"bool"}]),
        );
        let mut player = new_player(&document);
        set(&mut player, json!({"go":true}));
        player.update(0.5).unwrap();
        approx(x(&player), quarter);
        player.update(0.5).unwrap();
        approx(x(&player), half);
        player.update(1.).unwrap();
        approx(x(&player), 10.);
    }
}
/// Passes its input through and counts evaluations.
#[derive(Debug)]
struct Counter(Arc<AtomicUsize>);
impl PoseNode for Counter {
    fn evaluate(&self, context: &PoseContext<'_>) -> Result<Vec<LocalPose>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(context.inputs[0].to_vec())
    }
}
#[test]
fn inertialized_transition_decays_the_offset_without_evaluating_the_outgoing_state() {
    let count = Arc::new(AtomicUsize::new(0));
    let shared = count.clone();
    register_pose_node("test_inertial_counter", move |_| {
        Ok(Arc::new(Counter(shared.clone())))
    })
    .unwrap();
    let document = doc(
        json!([
            {"id":"a","node_type":"clip","params":{"clip":"a","speed":0}},
            {"id":"b","node_type":"clip","params":{"clip":"b","looping":false}},
            {"id":"counted","node_type":"custom_pose","params":{"node":"test_inertial_counter"}},
            {"id":"machine","node_type":"state_machine","params":{"states":["idle","walk"],"initial":"idle","transitions":[
                {"from":"idle","to":"walk","duration":1,"mode":"inertialize","parameter":"go","op":"eq","value":true}]}},
            {"id":"out","node_type":"output"}
        ]),
        json!([
            edge("a", "counted", "inputs"),
            edge("counted", "machine", "states"),
            edge("b", "machine", "states"),
            edge("machine", "out", "pose")
        ]),
        json!([{"name":"go","type":"bool"}]),
    );
    let mut player = new_player(&document);
    player.update(0.).unwrap();
    let before = count.load(Ordering::SeqCst);
    set(&mut player, json!({"go":true}));
    // The offset from the displayed 0 to the target's 10.25 decays while the target moves.
    player.update(0.25).unwrap();
    approx(x(&player), 10.25 - 10.25 * 0.75);
    player.update(0.25).unwrap();
    approx(x(&player), 10.5 - 10.25 * 0.5);
    player.update(0.5).unwrap();
    approx(x(&player), 11.);
    assert_eq!(count.load(Ordering::SeqCst), before);
}
#[test]
fn transition_condition_caps_are_typed_errors() {
    let leaf = json!({"parameter":"go","op":"eq","value":true});
    let compile = |condition: Value| {
        Graph::compile(&machine(
            0.,
            true,
            json!([{"from":"idle","to":"walk","duration":0,"condition":condition}]),
            json!([{"name":"go","type":"bool"}]),
        ))
    };
    let nested = |levels: usize| (0..levels).fold(leaf.clone(), |inner, _| json!({"not":inner}));
    assert!(compile(nested(MAX_CONDITION_DEPTH - 1)).is_ok());
    assert_eq!(
        compile(nested(MAX_CONDITION_DEPTH)).unwrap_err()[0].code,
        LIMIT_CODE
    );
    let wide = |count: usize| json!({"all": vec![leaf.clone(); count]});
    assert!(compile(wide(MAX_CONDITION_TERMS - 1)).is_ok());
    assert_eq!(
        compile(wide(MAX_CONDITION_TERMS)).unwrap_err()[0].code,
        LIMIT_CODE
    );
    for bad in [
        json!({"all":[]}),
        json!({"trigger":"missing"}),
        json!({"clip_finished":false}),
    ] {
        assert!(compile(bad.clone()).is_err(), "{bad}");
    }
}
/// Adds its authored offset to the first input, or to the rest pose without inputs.
#[derive(Debug)]
struct Shift(f32);
impl PoseNode for Shift {
    fn evaluate(&self, context: &PoseContext<'_>) -> Result<Vec<LocalPose>> {
        let mut pose = context.inputs.first().map_or(context.rest, |p| *p).to_vec();
        pose[0].translation.x += self.0;
        Ok(pose)
    }
}
#[test]
fn a_registered_native_pose_node_evaluates_in_a_graph() {
    let build = |config: &Value| {
        let by = config["by"]
            .as_f64()
            .ok_or_else(|| Error::Invalid("by is required".into()))?;
        Ok(Arc::new(Shift(by as f32)) as Arc<dyn PoseNode>)
    };
    register_pose_node("test_shift", build).unwrap();
    assert!(register_pose_node("test_shift", build).is_err());
    let mut document = doc(
        json!([
            {"id":"b","node_type":"clip","params":{"clip":"b","speed":0}},
            {"id":"shift","node_type":"custom_pose","params":{"node":"test_shift","config":{"by":5}}},
            {"id":"out","node_type":"output"}
        ]),
        json!([edge("b", "shift", "inputs"), edge("shift", "out", "pose")]),
        json!([]),
    );
    let mut player = new_player(&document);
    approx(x(&player), 15.);
    assert_eq!(player.update(0.25).unwrap().len(), 0);
    document.nodes[1].params.insert("config".into(), json!({}));
    assert!(Graph::compile(&document).is_err());
    document.nodes[1]
        .params
        .insert("node".into(), json!("test_unregistered"));
    assert!(Graph::compile(&document).is_err());
}
#[test]
fn restarting_a_nested_machine_exits_its_active_state_before_entering_the_initial_one() {
    let clip_node = |id: &str| json!({"id":id,"node_type":"clip","params":{"clip":id}});
    let document = doc(
        json!([
            clip_node("a"),
            clip_node("b"),
            clip_node("c"),
            {"id":"inner","node_type":"state_machine","params":{"states":["first","second"],"initial":"first","state_events":true,"transitions":[
                {"from":"first","to":"second","duration":0,"parameter":"advance","op":"eq","value":true}]}},
            {"id":"outer","node_type":"state_machine","params":{"states":["rest","nested"],"initial":"nested","transitions":[
                {"from":"nested","to":"rest","duration":0,"parameter":"leave","op":"eq","value":true},
                {"from":"rest","to":"nested","duration":0,"restart":true,"parameter":"leave","op":"eq","value":false}]}},
            {"id":"out","node_type":"output"}
        ]),
        json!([
            edge("a", "inner", "states"),
            edge("b", "inner", "states"),
            edge("c", "outer", "states"),
            edge("inner", "outer", "states"),
            edge("outer", "out", "pose")
        ]),
        json!([{"name":"advance","type":"bool"},{"name":"leave","type":"bool"}]),
    );
    let mut player = new_player(&document);
    set(&mut player, json!({"advance":true}));
    player.update(0.1).unwrap();
    set(&mut player, json!({"leave":true}));
    player.update(0.1).unwrap();
    set(&mut player, json!({}));
    player.update(0.1).unwrap();
    let changes: Vec<_> = player
        .state_events()
        .iter()
        .filter(|event| event.phase != StatePhase::Update)
        .map(|event| (event.phase, event.state.as_str()))
        .collect();
    assert_eq!(
        changes,
        [(StatePhase::Exit, "second"), (StatePhase::Enter, "first")]
    );
}
