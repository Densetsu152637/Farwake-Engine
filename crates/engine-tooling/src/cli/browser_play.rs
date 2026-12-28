//! Build the same native gameplay generation as `run`, with a private browser entry.
use super::{Outcome, build, errors::usage};
use crate::{artifacts, compiler::RunningGeneration};
use anyhow::Result;
use engine_project::Project;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

const BROWSER_MAIN: &str =
    "fn main() { std::process::exit(engine_tooling::browser_play::run(gameplay::configure)); }";

pub(super) fn launch(arguments: &[OsString]) -> Result<Outcome> {
    let [manifest] = arguments else {
        return Err(usage("Expected browser-play <manifest>"));
    };
    if manifest.as_encoded_bytes().starts_with(b"--") {
        return Err(usage("Expected browser-play <manifest>"));
    }
    let project = Project::load(Path::new(manifest))?;
    if build::rust_crate(&project)?.is_none() {
        return Err(engine_project::Error::new(
            "project.rust.missing",
            "Browser Play requires the project's Rust gameplay crate",
        )
        .into());
    }
    let target = std::env::var_os("ENGINE_NATIVE_TARGET_DIR").map(PathBuf::from);
    let (mut compiler, mut request) =
        build::compile_in(&project, target, Path::new(".derived/browser"))?;
    request.main_source = BROWSER_MAIN.into();
    request.offline = std::env::var("CARGO_NET_OFFLINE").is_ok_and(|flag| flag == "true");
    let saves =
        artifacts::confined_output_directory(&project.root, Path::new(".derived/browser/saves"))?;
    let cancel = AtomicBool::new(false);
    let artifact = compiler.compile(&request, &cancel)?;
    build::prune(&request, &artifact.directory);
    let args = [manifest.clone(), saves.into_os_string()];
    // Inherit stdout so readiness reaches the caller before the foreground game exits.
    let mut child = RunningGeneration::prepare(artifact, &args, &cancel)?;
    let _lifetime = child.start_with_lifetime_pipe()?;
    let exit = child.wait(&cancel)?;
    Ok(Outcome::Exit(exit.code.unwrap_or(3)))
}
