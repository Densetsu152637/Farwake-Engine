//! Runs the first-lit-frame measurement of `examples/prf_dx12_startup.rs` once per shader
//! compiler. The compiler is chosen once per process, so each run is a process of its own.

#[path = "../examples/prf_dx12_startup.rs"]
mod example;

use std::io::{Read, Seek};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Set in the child process, which measures and returns.
const CHILD: &str = "PRF_DX12_STARTUP_CHILD";
const DXC_PATH: &str = "ENGINE_DXC_PATH";
const TEST: &str = "first_lit_frame_command_names_its_shader_compiler";

/// The output of a measuring child, with `dxc` as the development opt-in.
fn child(executable: &Path, dxc: Option<&std::ffi::OsStr>) -> String {
    let mut command = Command::new(executable);
    let mut output = tempfile::tempfile().unwrap();
    command
        .current_dir(executable.parent().unwrap())
        .stdin(Stdio::null())
        .stdout(output.try_clone().unwrap())
        .stderr(Stdio::inherit())
        .args([TEST, "--exact", "--ignored", "--nocapture"])
        .env(CHILD, "1")
        .env_remove(DXC_PATH);
    if let Some(dxc) = dxc {
        command.env(DXC_PATH, dxc);
    }
    let start = Instant::now();
    let mut process = command.spawn().unwrap();
    let status = loop {
        match process.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < Duration::from_secs(300) => {
                std::thread::sleep(Duration::from_millis(50));
            }
            result => {
                let _ = process.kill();
                process.wait().unwrap();
                panic!("DX12 child timed out or failed to report status: {result:?}");
            }
        }
    };
    let mut text = String::new();
    output.rewind().unwrap();
    output.take(1024 * 1024).read_to_string(&mut text).unwrap();
    assert!(status.success(), "{status}: {text}");
    text
}

/// Check the measurement line from a successful child.
fn check(output: &str, compiler: &str) {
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
        example::run()
            .unwrap()
            .expect("a DirectX 12 adapter is required");
        return;
    }
    // The suite may have placed a shipped DXC next to the test binary. Keep
    // that installation intact and measure both runs beside no sidecars.
    let original = std::env::current_exe().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let executable = directory.path().join(original.file_name().unwrap());
    std::fs::copy(&original, &executable).unwrap();
    let dxc = std::env::var_os(DXC_PATH)
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| original.with_file_name("dxcompiler.dll"));
    check(
        &child(&executable, None),
        "FXC (no dxcompiler.dll beside the executable",
    );
    assert!(
        dxc.is_absolute() && dxc.is_file(),
        "set {DXC_PATH} to a DXC library or install a sidecar"
    );
    check(
        &child(&executable, Some(dxc.as_os_str())),
        "DXC (the development library named by ENGINE_DXC_PATH)",
    );
}
