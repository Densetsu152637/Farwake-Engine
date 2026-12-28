//! A text writer and a graph on the same entity. Their grants are independent.
use super::*;
use engine_project::scripting::{SCRIPT_GRAPH, ScriptGraph, TEXT_SCRIPT, TextScript};

fn writer_project(target: &str, field: &str, value: &str) -> tempfile::TempDir {
    let dir = graph_project(&[]);
    let source = format!(
        r#"fn on_start() {{
            engine::component_set("{target}", "seed", 7);
            engine::component_set("{target}", "{field}", {value});
        }}"#
    );
    fs::write(dir.path().join("writer.rhai"), source).unwrap();
    let manifest_path = dir.path().join("project.json");
    let mut manifest: Value = serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
    manifest["assets"].as_array_mut().unwrap().push(json!({
        "id": "writer", "kind": "text_script", "path": "writer.rhai"
    }));
    fs::write(manifest_path, manifest.to_string()).unwrap();
    let scene_path = dir.path().join("scene.json");
    let mut scene: Value = serde_json::from_slice(&fs::read(&scene_path).unwrap()).unwrap();
    scene["entities"][0]["components"]["custom"][TEXT_SCRIPT] = json!({
        "version": 1, "data": {"script": "writer", "capabilities": {"write": [target]}}
    });
    fs::write(scene_path, scene.to_string()).unwrap();
    dir
}

fn writer_fault(runtime: &Runtime) -> Option<String> {
    scripting::status(runtime.app().world())
        .unwrap()
        .instances
        .into_iter()
        .find(|instance| instance.graph == "writer")
        .unwrap()
        .fault
        .map(|fault| fault.code)
}

#[test]
fn component_writes_cannot_grant_authority_to_either_backend_after_reload() {
    let _declared = probe::declare(probe::builtins);
    for target in [TEXT_SCRIPT, SCRIPT_GRAPH] {
        let dir = writer_project(target, "capabilities", r#"#{ grants: ["probe"] }"#);
        let mut runtime = runtime(&dir);
        run_once(&mut runtime);
        let first_fault = writer_fault(&runtime);
        fs::write(
            dir.path().join("writer.rhai"),
            "fn on_start() { engine::probe_mark(9); }",
        )
        .unwrap();
        runtime.reload_script_asset("writer").unwrap();
        runtime.tick(0.1, InputSnapshot::default()).unwrap();
        let world = runtime.app().world();
        assert!(world.resource::<Marks>().0.is_empty(), "{target}");
        assert_eq!(first_fault.as_deref(), Some("script.capability.denied"));
        assert_eq!(
            writer_fault(&runtime).as_deref(),
            Some("script.capability.denied")
        );
        let hero = runtime.entity("hero").unwrap();
        let graph = world.get::<ScriptGraph>(hero).unwrap();
        let text = world.get::<TextScript>(hero).unwrap();
        assert!(graph.capabilities.grants.is_empty() && text.capabilities.grants.is_empty());
        assert_eq!(
            (graph.seed, text.seed),
            (0, 0),
            "discard the earlier seed write"
        );
    }
}

#[test]
fn component_writes_preserve_script_identity_and_policy() {
    let _declared = probe::declare(probe::builtins);
    for (target, field, value) in [
        (SCRIPT_GRAPH, "graph", r#""script""#),
        (TEXT_SCRIPT, "script", r#""writer""#),
        (SCRIPT_GRAPH, "fault_policy", r#""stop_runtime""#),
        (TEXT_SCRIPT, "fuel_per_tick", "5000"),
        (TEXT_SCRIPT, "enabled", "false"),
        (SCRIPT_GRAPH, "capabilities", r#"#{ emit: "any" }"#),
    ] {
        let dir = writer_project(target, field, value);
        let mut runtime = runtime(&dir);
        run_once(&mut runtime);
        assert_eq!(
            writer_fault(&runtime).as_deref(),
            Some("script.capability.denied"),
            "{target}.{field}"
        );
    }
}

#[test]
fn a_later_fault_discards_staged_writes_but_retains_direct_native_effects() {
    let _declared = probe::declare(probe::builtins);
    let dir = project_with(
        "text_script",
        "effects.rhai",
        r#"fn on_start() {
            engine::component_set("engine.TextScript", "seed", 7);
            engine::probe_mark(9);
            engine::component_get("engine.ScriptGraph", "seed");
        }"#,
        TEXT_SCRIPT,
        "script",
        &[probe::GRANT],
    );
    let mut runtime = runtime(&dir);
    register_builtin_fn(runtime.app_mut(), "engine.probe_mark", mark).unwrap();
    runtime.start().unwrap();
    let hero = runtime.entity("hero").unwrap();
    runtime
        .app_mut()
        .world_mut()
        .get_mut::<TextScript>(hero)
        .unwrap()
        .capabilities
        .write
        .push(TEXT_SCRIPT.into());
    runtime.tick(0.1, InputSnapshot::default()).unwrap();
    let world = runtime.app().world();
    let status = scripting::status(world).unwrap();
    let fault = status.instances[0].fault.as_ref().unwrap();
    assert_eq!(fault.code, "script.capability.denied");
    assert_eq!(world.resource::<Marks>().0, [9]);
    assert_eq!(world.get::<TextScript>(hero).unwrap().seed, 0);
}

#[test]
fn component_writes_can_still_change_an_authorized_seed() {
    let _declared = probe::declare(probe::builtins);
    for target in [TEXT_SCRIPT, SCRIPT_GRAPH] {
        let dir = writer_project(target, "seed", "11");
        let mut runtime = runtime(&dir);
        run_once(&mut runtime);
        runtime.tick(0.1, InputSnapshot::default()).unwrap();
        assert_eq!(writer_fault(&runtime), None, "{target}");
        let world = runtime.app().world();
        let hero = runtime.entity("hero").unwrap();
        let seed = if target == SCRIPT_GRAPH {
            world.get::<ScriptGraph>(hero).unwrap().seed
        } else {
            world.get::<TextScript>(hero).unwrap().seed
        };
        assert_eq!(seed, 11);
    }
}
