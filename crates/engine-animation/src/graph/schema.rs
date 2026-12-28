use engine_graph::{
    GraphDiagnostic, GraphDocument, GraphKind, GraphLimits, NodeTypeDef, NodeTypeRegistry,
    ParamDef, ParamType, PortDef, PortType,
};
use serde_json::json;
fn pose() -> PortType {
    PortType::Custom("animation.pose".into())
}
fn param(name: &str, ty: ParamType) -> ParamDef {
    ParamDef::new(name, ty).required()
}
fn source(name: &str) -> NodeTypeDef {
    NodeTypeDef::new(name, "animation", "Evaluates a local pose")
        .port(PortDef::output("pose", pose()).multiple())
}
/// Shared palette and validation contract for the `animation` graph kind.
pub fn kind() -> GraphKind {
    let registry = NodeTypeRegistry::new()
        .with(
            NodeTypeDef::new("output", "animation", "Final local pose")
                .root()
                .port(PortDef::input("pose", pose()).required()),
        )
        .with(
            source("clip")
                .param(param("clip", ParamType::String).max_len(128))
                .param(ParamDef::new("looping", ParamType::Bool).default_value(json!(true)))
                .param(
                    ParamDef::new("speed", ParamType::Float)
                        .range(0., 100.)
                        .default_value(json!(1.)),
                ),
        )
        .with(
            source("retarget_clip")
                .param(param("clip", ParamType::String).max_len(128))
                .param(param("source_rig", ParamType::String).max_len(128))
                .param(param("target_rig", ParamType::String).max_len(128))
                .param(param("mapping", ParamType::Json))
                .param(ParamDef::new("looping", ParamType::Bool).default_value(json!(true)))
                .param(
                    ParamDef::new("speed", ParamType::Float)
                        .range(0., 100.)
                        .default_value(json!(1.)),
                ),
        )
        .with(
            source("blend")
                .port(PortDef::input("a", pose()).required())
                .port(PortDef::input("b", pose()).required())
                .param(param("parameter", ParamType::Variable).variable_types(&[PortType::Float])),
        )
        .with(
            source("blend1d")
                .port(PortDef::input("samples", pose()).multiple().required())
                .param(param("parameter", ParamType::Variable).variable_types(&[PortType::Float]))
                .param(param("positions", ParamType::Json)),
        )
        .with(
            source("blend2d")
                .port(PortDef::input("samples", pose()).multiple().required())
                .param(param("x", ParamType::Variable).variable_types(&[PortType::Float]))
                .param(param("y", ParamType::Variable).variable_types(&[PortType::Float]))
                .param(param("positions", ParamType::Json))
                .param(param("triangles", ParamType::Json)),
        )
        .with(
            source("ik_two_bone")
                .port(PortDef::input("input", pose()).required())
                .param(param("root", ParamType::Int).range(0., 4095.))
                .param(param("mid", ParamType::Int).range(0., 4095.))
                .param(param("end", ParamType::Int).range(0., 4095.))
                .param(param("target", ParamType::Variable).variable_types(&[PortType::Vec3]))
                .param(param("pole", ParamType::Variable).variable_types(&[PortType::Vec3]))
                .param(param("weight", ParamType::Variable).variable_types(&[PortType::Float]))
                .param(
                    ParamDef::new("min_bend", ParamType::Float)
                        .range(0., std::f64::consts::PI)
                        .default_value(json!(0.)),
                )
                .param(
                    ParamDef::new("max_bend", ParamType::Float)
                        .range(0., std::f64::consts::PI)
                        .default_value(json!(std::f64::consts::PI)),
                ),
        )
        .with(
            source("state_machine")
                .port(PortDef::input("states", pose()).multiple().required())
                .param(param("states", ParamType::Json))
                .param(param("initial", ParamType::String))
                .param(param("transitions", ParamType::Json))
                .param(ParamDef::new("state_events", ParamType::Bool).default_value(json!(false))),
        )
        .with(
            source("custom_pose")
                .port(PortDef::input("inputs", pose()).multiple())
                .param(param("node", ParamType::String).max_len(128))
                .param(ParamDef::new("config", ParamType::Json).default_value(json!({}))),
        );
    let registry = constraint_nodes(registry);
    GraphKind::new(
        "animation",
        "Validated pose graphs, blend spaces and two-bone IK",
        registry,
    )
    .limits(GraphLimits {
        max_nodes: 256,
        max_edges: 1024,
        max_variables: 64,
    })
    .variable_types(&[PortType::Bool, PortType::Float, PortType::Vec3])
    .check(check)
}
/// A node that changes one input pose.
fn filter(name: &str) -> NodeTypeDef {
    source(name).port(PortDef::input("input", pose()).required())
}
fn joint(name: &str) -> ParamDef {
    param(name, ParamType::Int).range(0., 4095.)
}
fn optional(name: &str, default: serde_json::Value) -> ParamDef {
    ParamDef::new(name, ParamType::Json).default_value(default)
}
fn constraint_nodes(registry: NodeTypeRegistry) -> NodeTypeRegistry {
    let constraint = |name: &str| {
        filter(name)
            .param(joint("joint"))
            .param(param("sources", ParamType::Json))
            .param(optional("weight", json!(1.)))
    };
    registry
        .with(
            filter("look_at")
                .param(joint("joint"))
                .param(param("targets", ParamType::Json))
                .param(optional("axis", json!([0., 0., 1.])))
                .param(optional("limit", json!(std::f32::consts::PI)))
                .param(optional("weight", json!(1.))),
        )
        .with(
            filter("chain_ik")
                .param(param("joints", ParamType::Json))
                .param(param("target", ParamType::Variable).variable_types(&[PortType::Vec3]))
                .param(optional("solver", json!("fabrik")))
                .param(optional("iterations", json!(16)))
                .param(optional("tolerance", json!(0.001)))
                .param(optional("weight", json!(1.))),
        )
        .with(
            filter("twist")
                .param(joint("source"))
                .param(param("joints", ParamType::Json))
                .param(optional("axis", json!([1., 0., 0.])))
                .param(optional("weight", json!(1.))),
        )
        .with(
            filter("humanoid_ik")
                .param(param("definition", ParamType::Json))
                .param(optional("goals", json!(null)))
                .param(optional("gaze", json!(null)))
                .param(optional("grounding", json!(null))),
        )
        .with(
            filter("spring_chain")
                .param(param("joints", ParamType::Json))
                .param(optional("stiffness", json!(80.)))
                .param(optional("damping", json!(0.1)))
                .param(optional("gravity", json!([0., -9.81, 0.])))
                .param(optional("angle_limit", json!(std::f32::consts::PI)))
                .param(optional("radius", json!(0.)))
                .param(optional("colliders", json!([])))
                .param(optional("weight", json!(1.))),
        )
        .with(
            filter("trail")
                .param(param("joints", ParamType::Json))
                .param(optional("delay", json!(0.1)))
                .param(optional("weight", json!(1.))),
        )
        .with(constraint("position_constraint"))
        .with(constraint("rotation_constraint"))
        .with(constraint("parent_constraint"))
        .with(
            filter("bone_override")
                .param(joint("joint"))
                .param(param("operation", ParamType::String))
                .param(optional("source", json!(null)))
                .param(optional("translation", json!(null)))
                .param(optional("rotation", json!(null)))
                .param(optional("scale", json!(null)))
                .param(optional("weight", json!(1.))),
        )
}
fn check(document: &GraphDocument) -> Vec<GraphDiagnostic> {
    super::compile::compile_semantics(document)
        .err()
        .into_iter()
        .collect()
}
