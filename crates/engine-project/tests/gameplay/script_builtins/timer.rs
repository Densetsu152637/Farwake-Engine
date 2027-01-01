//! A distinct module function can share the text timer's argument types.
use super::*;

pub(super) fn declaration(name: &'static str) -> BuiltinDecl {
    let signature = FnSig::new(
        &[("seconds", ValueType::Float), ("callback", ValueType::Str)],
        None,
    )
    .effects(Effects::WRITE_SELF);
    BuiltinDecl::new(name, signature).requires(probe::GRANT)
}

fn record(
    cx: &mut NativeCx<'_, World>,
    args: &[Script],
) -> std::result::Result<Script, ScriptError> {
    assert!(matches!(args, [Script::Float(0.5), Script::Str(s)] if s.as_ref() == "ready"));
    cx.world.resource_mut::<Marks>().0.push(7);
    Ok(Script::Unit)
}

fn check_timer(dir: &tempfile::TempDir) {
    let _declared = probe::declare(|| vec![declaration("engine.after_tick")]);
    let mut runtime = runtime(dir);
    register_builtin_fn(runtime.app_mut(), "engine.after_tick", record).unwrap();
    runtime.start().unwrap();
    for _ in 0..2 {
        runtime.tick(0.1, InputSnapshot::default()).unwrap();
    }
    assert_eq!(runtime.app().world().resource::<Marks>().0, [7]);
}

#[test]
fn a_graph_can_call_a_distinct_timer_shaped_builtin() {
    let graph = json!({"version": 1, "kind": "script_graph", "variables": [],
        "nodes": [
            {"id":"start", "node_type":"on_start", "params":{}},
            {"id":"delay", "node_type":"const", "params":{"type":"float","value":0.5}},
            {"id":"callback", "node_type":"const", "params":{"type":"string","value":"ready"}},
            {"id":"mark", "node_type":"call", "params":{"function":"engine.after_tick"},
             "ports":[
                {"name":"exec", "direction":"in", "type":"flow", "multiple":true},
                {"name":"then", "direction":"out", "type":"flow", "multiple":true},
                {"name":"seconds", "direction":"in", "type":"float"},
                {"name":"callback", "direction":"in", "type":"string"}
             ]}
        ],
        "edges":[
            {"from":{"node":"start","port":"then"},"to":{"node":"mark","port":"exec"}},
            {"from":{"node":"delay","port":"value"},"to":{"node":"mark","port":"seconds"}},
            {"from":{"node":"callback","port":"value"},"to":{"node":"mark","port":"callback"}}
        ]
    });
    check_timer(&project_with(
        "graph",
        "timer.graph.json",
        &graph.to_string(),
        "engine.ScriptGraph",
        "graph",
        &[probe::GRANT],
    ));
}

#[cfg(feature = "text-scripting")]
#[test]
fn text_timer_dispatches_to_a_distinct_timer_shaped_builtin() {
    let source = r#"
        fn on_start() { engine::after(0.05, "later"); }
        fn later() { engine::after_tick(0.5, "ready"); }
    "#;
    check_timer(&project_with(
        "text_script",
        "timer.rhai",
        source,
        "engine.TextScript",
        "script",
        &[probe::GRANT],
    ));
}
