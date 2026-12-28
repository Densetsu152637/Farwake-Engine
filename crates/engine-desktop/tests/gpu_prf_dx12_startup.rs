//! Runs the first-lit-frame measurement of `examples/prf_dx12_startup.rs` once per shader
//! compiler. The compiler is chosen once per process, so each run is a process of its own.

#[path = "../examples/prf_dx12_startup.rs"]
mod example;

use std::process::Command;

/// Set in the child process, which measures and returns.
const CHILD: &str = "PRF_DX12_STARTUP_CHILD";
const DXC_PATH: &str = "ENGINE_DXC_PATH";
const TEST: &str = "first_lit_frame_command_names_its_shader_compiler";

/// The output of a measuring child, with `dxc` as the development opt-in.
fn child(dxc: Option<&std::ffi::OsStr>) -> String {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([TEST, "--exact", "--ignored", "--nocapture"])
        .env(CHILD, "1")
        .env_remove(DXC_PATH);
    if let Some(dxc) = dxc {
        command.env(DXC_PATH, dxc);
    }
    let output = command.output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        output.status.success(),
        "{text}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    text
}

/// Check the measurement line, or report that there was none to take.
fn check(output: &str, compiler: &str) {
    if output.contains("skipped: no DirectX 12 adapter") {
        eprintln!("skipped: no DirectX 12 adapter");
        return;
    }
    // The test harness prints on the same line as the first output of a test.
    let line = output
        .lines()
        .find_map(|line| line.find('{').map(|at| &line[at..]))
        .unwrap_or_else(|| panic!("no measurement in {output}"));
    eprintln!("{line}");
    let value: serde_json::Value = serde_json::from_str(line).unwrap();
    let named = value["compiler"].as_str().unwrap();
    assert!(named.starts_with(compiler), "{named}");
    assert!(
        value["first_lit_frame_ms"].as_f64().unwrap() > 0.0,
        "{line}"
    );
}

#[test]
#[ignore = "needs a graphics card with DirectX 12"]
fn first_lit_frame_command_names_its_shader_compiler() {
    if std::env::var_os(CHILD).is_some() {
        example::run().unwrap();
        return;
    }
    check(&child(None), "FXC (");
    match std::env::var_os(DXC_PATH) {
        Some(dxc) => check(
            &child(Some(&dxc)),
            "DXC (the development library named by ENGINE_DXC_PATH)",
        ),
        None => eprintln!("DXC not measured: {DXC_PATH} names no dxcompiler.dll"),
    }
}
