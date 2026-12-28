//! Built-ins that a feature module declares in the core and a downstream crate implements by
//! name: validation, startup checks, the grant, and calls from graphs and text scripts.
use bevy_ecs::prelude::*;
use engine_project::{
    Result,
    scripting::{
        BuiltinCapability, BuiltinDecl, builtin_declarations, builtin_signatures, probe,
        register_builtin_fn,
    },
    *,
};
use engine_script::{Effects, FnSig, NativeCx, ScriptError, Value as Script, ValueType};
use serde_json::{Value, json};
use std::fs;

#[cfg(feature = "text-scripting")]
mod component_writes;
mod stop_grants;

#[derive(Resource, Default)]
struct Marks(Vec<i64>);

fn mark(cx: &mut NativeCx<'_, World>, args: &[Script]) -> std::result::Result<Script, ScriptError> {
    if let Script::Int(n) = args[0] {
        cx.world.resource_mut::<Marks>().0.push(n);
    }
    Ok(Script::Unit)
}

fn code_of(error: &Error) -> String {
    error.diagnostics[0].code.clone()
}

/// A graph that calls `engine.probe_mark(7)` from the given entry point.
fn marking_graph(entry: &str) -> String {
    json!({"version": 1, "kind": "script_graph", "variables": [],
    "nodes": [
        {"id": "start", "node_type": entry, "params": {}},
        {"id": "seven", "node_type": "const", "params": {"type": "int", "value": 7}},
        {"id": "mark", "node_type": "call", "params": {"function": "engine.probe_mark"},
         "ports": [
            {"name": "exec", "direction": "in", "type": "flow", "multiple": true},
            {"name": "then", "direction": "out", "type": "flow", "multiple": true},
            {"name": "n", "direction": "in", "type": "int", "multiple": false}
         ]}
    ],
    "edges": [
        {"from": {"node": "start", "port": "then"}, "to": {"node": "mark", "port": "exec"}},
        {"from": {"node": "seven", "port": "value"}, "to": {"node": "mark", "port": "n"}}
    ]})
    .to_string()
}

/// One entity `hero` running `source` through `component`, holding `grants`.
fn project_with(
    kind: &str,
    file: &str,
    source: &str,
    component: &str,
    field: &str,
    grants: &[&str],
) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join(file), source).unwrap();
    let manifest = json!({"schema": 1, "name": "builtin-test", "startup_scene": "scene.json",
        "assets": [{"id": "script", "kind": kind, "path": file}]});
    fs::write(dir.path().join("project.json"), manifest.to_string()).unwrap();
    let mut data = json!({"capabilities": {"grants": grants}});
    data[field] = json!("script");
    let mut custom = json!({});
    custom[component] = json!({"version": 1, "data": data});
    let scene = json!({"schema": 1, "scene_id": "main", "entities": [
        {"id": "hero", "name": "hero", "components": {"custom": custom}}]});
    fs::write(dir.path().join("scene.json"), scene.to_string()).unwrap();
    dir
}

fn graph_project(grants: &[&str]) -> tempfile::TempDir {
    project_with(
        "graph",
        "script.graph.json",
        &marking_graph("on_start"),
        "engine.ScriptGraph",
        "graph",
        grants,
    )
}

fn load(dir: &tempfile::TempDir) -> Result<Project> {
    Project::load(dir.path().join("project.json"))
}

fn runtime(dir: &tempfile::TempDir) -> Runtime {
    let mut runtime = Runtime::new(load(dir).unwrap()).unwrap();
    runtime
        .app_mut()
        .world_mut()
        .insert_resource(Marks::default());
    runtime
}

fn run_once(runtime: &mut Runtime) -> (Vec<i64>, Value) {
    register_builtin_fn(runtime.app_mut(), "engine.probe_mark", mark).unwrap();
    runtime.start().unwrap();
    runtime.tick(0.1, InputSnapshot::default()).unwrap();
    let scripts = serde_json::to_value(runtime.try_snapshot().unwrap().scripts).unwrap();
    (
        runtime.app().world().resource::<Marks>().0.clone(),
        scripts["instances"][0]["fault"].clone(),
    )
}

#[test]
fn native_script_adapters_cannot_register_under_an_alias() {
    let _declared = probe::declare(probe::builtins);
    let dir = graph_project(&[]);
    let mut project = load(&dir).unwrap();
    let mut graph = scripting::descriptor();
    graph.name = "game.GraphAlias".into();
    let mut text = scripting::text_descriptor();
    text.name = "game.TextAlias".into();
    project.component_catalog = ComponentCatalog::new(vec![graph, text]).unwrap();
    let mut runtime = Runtime::new(project).unwrap();
    for error in [
        register_component::<scripting::ScriptGraph>(runtime.app_mut(), "game.GraphAlias", 1),
        register_component::<scripting::TextScript>(runtime.app_mut(), "game.TextAlias", 1),
    ] {
        let error = error.unwrap_err();
        assert_eq!(code_of(&error), "component.schema.invalid");
        assert_eq!(
            error.diagnostics[0].message,
            "Component adapter already registered"
        );
    }
}

#[test]
fn a_granted_module_built_in_runs_from_a_graph() {
    let _declared = probe::declare(probe::builtins);
    let dir = graph_project(&[probe::GRANT]);
    let (marks, fault) = run_once(&mut runtime(&dir));
    assert_eq!(marks, [7]);
    assert!(fault.is_null(), "{fault}");
}

#[test]
fn a_graph_without_the_grant_never_reaches_the_module_built_in() {
    let _declared = probe::declare(probe::builtins);
    let dir = graph_project(&[]);
    let (marks, fault) = run_once(&mut runtime(&dir));
    assert!(marks.is_empty());
    assert_eq!(fault["code"], "script.capability.denied");
}

#[cfg(feature = "text-scripting")]
#[test]
fn a_module_built_in_runs_from_a_text_script_only_with_its_grant() {
    let _declared = probe::declare(probe::builtins);
    let source = "fn on_start() { engine::probe_mark(7); }";
    let text = |grants: &[&str]| {
        project_with(
            "text_script",
            "script.rhai",
            source,
            "engine.TextScript",
            "script",
            grants,
        )
    };
    let (marks, fault) = run_once(&mut runtime(&text(&[probe::GRANT])));
    assert_eq!(marks, [7]);
    assert!(fault.is_null(), "{fault}");
    let (marks, fault) = run_once(&mut runtime(&text(&[])));
    assert!(marks.is_empty());
    assert_eq!(fault["code"], "script.capability.denied");
}

#[test]
fn a_graph_calling_a_module_built_in_is_checked_without_game_code() {
    let dir = graph_project(&[probe::GRANT]);
    assert_eq!(code_of(&load(&dir).unwrap_err()), "script.call.unknown");
    let _declared = probe::declare(probe::builtins);
    // No runtime and no implementation: the declaration alone is enough.
    load(&dir).unwrap();
    assert!(
        builtin_signatures()
            .iter()
            .any(|(name, _)| *name == "engine.probe_mark")
    );
}

#[test]
fn a_module_built_in_without_an_implementation_fails_start() {
    let _declared = probe::declare(probe::builtins);
    let dir = graph_project(&[probe::GRANT]);
    let error = runtime(&dir).start().unwrap_err();
    assert_eq!(code_of(&error), "script.function.unregistered");
}

#[test]
fn duplicate_and_undeclared_built_in_names_are_typed_errors() {
    let _declared = probe::declare(probe::builtins);
    let dir = graph_project(&[]);
    let mut runtime = runtime(&dir);
    let app = runtime.app_mut();
    register_builtin_fn(app, "engine.probe_mark", mark).unwrap();
    for name in ["engine.probe_mark", "engine.time"] {
        let error = register_builtin_fn(app, name, mark).unwrap_err();
        assert_eq!(code_of(&error), "script.function.duplicate", "{name}");
    }
    for name in ["engine.nothing", ""] {
        let error = register_builtin_fn(app, name, mark).unwrap_err();
        assert_eq!(code_of(&error), "script.function.invalid", "{name}");
    }
    // The same name declared by two modules.
    let _again = probe::declare(probe::builtins);
    let error = builtin_declarations().unwrap_err();
    assert_eq!(code_of(&error), "script.function.duplicate");
}

fn reserved_timer() -> Vec<BuiltinDecl> {
    vec![BuiltinDecl::new("engine.after", FnSig::new(&[], None)).ungated()]
}

#[test]
fn graph_validation_rejects_duplicate_and_reserved_builtin_declarations() {
    let _module = probe::declare(probe::builtins);
    let dir = graph_project(&[probe::GRANT]);
    let project = load(&dir).unwrap();
    for (module, expected) in [
        (
            probe::builtins as scripting::BuiltinModule,
            "script.function.duplicate",
        ),
        (reserved_timer, "script.function.invalid"),
    ] {
        let _invalid = probe::declare(module);
        assert_eq!(
            code_of(&graphs::load_graph(&project, "script").unwrap_err()),
            expected
        );
        assert_eq!(code_of(&load(&dir).unwrap_err()), expected);
        assert_eq!(code_of(&builtin_declarations().unwrap_err()), expected);
        assert!(builtin_signatures().is_empty());
        assert!(scripting::signature_table(&project).is_empty());
    }
    graphs::load_graph(&project, "script").unwrap();
}

fn unmarked() -> Vec<BuiltinDecl> {
    vec![BuiltinDecl::new(
        "engine.probe_unmarked",
        FnSig::new(&[], Some(ValueType::Int)).pure(),
    )]
}

fn ungated_writer() -> Vec<BuiltinDecl> {
    vec![
        BuiltinDecl::new(
            "engine.probe_writer",
            FnSig::new(&[], None).effects(Effects::WRITE_SELF),
        )
        .ungated(),
    ]
}

fn nameless() -> Vec<BuiltinDecl> {
    vec![BuiltinDecl::new("", FnSig::new(&[], None)).ungated()]
}

/// `InBody` is reserved for the engine's own built-ins, but the public field can hold it.
fn in_body_writer() -> Vec<BuiltinDecl> {
    let mut declaration = BuiltinDecl::new(
        "engine.probe_body_writer",
        FnSig::new(&[], None).effects(Effects::WRITE_SELF),
    );
    declaration.capability = Some(BuiltinCapability::InBody);
    vec![declaration]
}

fn empty_grant() -> Vec<BuiltinDecl> {
    vec![
        BuiltinDecl::new(
            "engine.probe_empty_grant",
            FnSig::new(&[], None).effects(Effects::WRITE_SELF),
        )
        .requires(""),
    ]
}

#[test]
fn a_module_declaration_without_a_fitting_capability_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("scene.json"),
        json!({"schema": 1, "scene_id": "main", "entities": []}).to_string(),
    )
    .unwrap();
    fs::write(
        dir.path().join("project.json"),
        json!({"schema": 1, "name": "builtin-test", "startup_scene": "scene.json", "assets": []})
            .to_string(),
    )
    .unwrap();
    for module in [
        unmarked,
        ungated_writer,
        nameless,
        in_body_writer,
        empty_grant,
    ] {
        let _declared = probe::declare(module);
        let error = builtin_declarations().unwrap_err();
        assert_eq!(code_of(&error), "script.function.invalid");
        let error = Runtime::new(load(&dir).unwrap()).err().unwrap();
        assert_eq!(code_of(&error), "script.function.invalid");
    }
    let _runtime = Runtime::new(load(&dir).unwrap()).unwrap();
}

#[test]
fn the_engine_built_ins_keep_their_names_and_each_declares_a_capability() {
    let declarations = builtin_declarations().unwrap();
    let names: Vec<&str> = declarations.iter().map(|d| d.name).collect();
    assert_eq!(
        names,
        [
            "engine.self",
            "engine.find_entity",
            "engine.position",
            "engine.set_position",
            "engine.component_get",
            "engine.component_set",
            "engine.emit",
            "engine.log",
            "engine.random_int",
            "engine.random_float",
            "engine.time",
        ]
    );
    for declaration in &declarations {
        let capability = declaration.capability.unwrap();
        assert!(!matches!(capability, BuiltinCapability::Grant(_)));
        if capability == BuiltinCapability::None {
            assert!(Effects::READ_WORLD.contains(declaration.sig.effects));
        }
    }
}
