//! Starts the CSV and trace capture of a run from the environment. Project files
//! are never read for it (see `docs/profiling.md`).
use anyhow::{Context, Result};
use engine_core::EngineApp;
use std::{ffi::OsString, path::PathBuf};

/// Environment variable naming the CSV file of a run: one row per tick.
const CSV_ENV_VAR: &str = "ENGINE_PROFILE_CSV";
/// Environment variable naming the Chrome trace file of a run, which needs the
/// `trace-export` feature of `engine-core`.
const TRACE_ENV_VAR: &str = "ENGINE_PROFILE_TRACE";

/// Start the capture the environment asks for; unset or blank variables ask for none.
///
/// # Errors
///
/// Returns an error if a named file cannot be created, or a trace is asked from a
/// build without the feature.
pub(super) fn attach(app: &mut EngineApp) -> Result<()> {
    attach_from(app, |name| std::env::var_os(name))
}

fn attach_from(app: &mut EngineApp, variable: impl Fn(&str) -> Option<OsString>) -> Result<()> {
    let path = |name| {
        variable(name)
            .filter(|value| !value.to_string_lossy().trim().is_empty())
            .map(PathBuf::from)
    };
    let (csv, trace) = (path(CSV_ENV_VAR), path(TRACE_ENV_VAR));
    app.start_capture(csv.as_deref(), trace.as_deref())
        .map_err(|error| anyhow::anyhow!("{error:#}"))
        .with_context(|| format!("starting the {CSV_ENV_VAR} and {TRACE_ENV_VAR} capture"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_capture_path_comes_from_the_environment_and_blank_means_none() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("run.csv");
        let mut app = EngineApp::new();
        attach_from(&mut app, |_| None).unwrap();
        attach_from(&mut app, |_| Some("  ".into())).unwrap();
        app.tick(0.1).unwrap();
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);

        attach_from(&mut app, |name| {
            (name == CSV_ENV_VAR).then(|| file.clone().into_os_string())
        })
        .unwrap();
        app.tick(0.1).unwrap();
        app.shutdown().unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap().lines().count(), 2);
    }

    #[test]
    fn an_unwritable_environment_path_is_an_error_naming_the_variable() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("missing").join("run.csv");
        let mut app = EngineApp::new();
        let error = attach_from(&mut app, |name| {
            (name == CSV_ENV_VAR).then(|| file.clone().into_os_string())
        })
        .unwrap_err();
        let text = format!("{error:#}");
        assert!(
            text.contains(CSV_ENV_VAR) && text.contains("run.csv"),
            "{text}"
        );
    }
}
