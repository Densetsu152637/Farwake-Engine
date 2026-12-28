//! Stop handlers may use only grants still held by the retiring instance.
use super::*;
use engine_project::scripting::{SCRIPT_GRAPH, ScriptGraph, TextScript};

#[derive(Clone, Copy, Debug)]
enum Change {
    Replace(&'static [&'static str]),
    Remove,
    Reload,
    Shutdown,
}

fn stop_marks(component: &str, grants: &[&str], change: Change) -> Vec<i64> {
    let dir = if component == SCRIPT_GRAPH {
        project_with(
            "graph",
            "stop.graph.json",
            &marking_graph("on_stop"),
            component,
            "graph",
            grants,
        )
    } else {
        project_with(
            "text_script",
            "stop.rhai",
            "fn on_stop() { engine::probe_mark(7); }",
            component,
            "script",
            grants,
        )
    };
    let mut runtime = runtime(&dir);
    let (marks, fault) = run_once(&mut runtime);
    assert!(marks.is_empty() && fault.is_null(), "{fault}");
    let hero = runtime.entity("hero").unwrap();
    let world = runtime.app_mut().world_mut();
    match change {
        Change::Replace(next) => {
            let mut value = catalog::snapshot(world, hero)
                .unwrap()
                .remove(component)
                .unwrap();
            value.data["seed"] = json!(9);
            value.data["capabilities"]["grants"] = json!(next);
            catalog::prepare_component_write(world, hero, component, value)
                .unwrap()
                .apply(world);
        }
        Change::Remove => {
            world.entity_mut(hero).remove::<(ScriptGraph, TextScript)>();
        }
        Change::Reload => runtime.reload_script_asset("script").unwrap(),
        Change::Shutdown => runtime.stop().unwrap(),
    }
    if !matches!(change, Change::Shutdown) {
        runtime.tick(0.1, InputSnapshot::default()).unwrap();
    }
    runtime.app().world().resource::<Marks>().0.clone()
}

fn check_stop(component: &str) {
    let _declared = probe::declare(probe::builtins);
    let granted: &[&str] = &[probe::GRANT];
    for (before, change, expected) in [
        (granted, Change::Replace(&[]), vec![]),
        (granted, Change::Remove, vec![]),
        (&[][..], Change::Replace(granted), vec![]),
        (granted, Change::Replace(granted), vec![7]),
        (granted, Change::Reload, vec![7]),
        (granted, Change::Shutdown, vec![7]),
    ] {
        assert_eq!(
            stop_marks(component, before, change),
            expected,
            "{change:?}"
        );
    }
}

#[test]
fn graph_stop_respects_revoked_and_retained_grants() {
    check_stop(SCRIPT_GRAPH);
}

#[cfg(feature = "text-scripting")]
#[test]
fn text_stop_respects_revoked_and_retained_grants() {
    check_stop(scripting::TEXT_SCRIPT);
}
