//! The facade's feature table.

#[test]
fn the_facade_forwards_the_trace_export_feature_of_engine_core() {
    let manifest = include_str!("../Cargo.toml");
    assert!(
        manifest
            .lines()
            .any(|line| line.trim() == r#"trace-export = ["engine-core/trace-export"]"#),
        "engine must forward trace-export to engine-core"
    );
}
