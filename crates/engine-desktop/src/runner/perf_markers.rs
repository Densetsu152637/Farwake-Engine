//! Starts the CSV and trace capture of a run from the environment. Project files
//! are never read for it (see `docs/profiling.md`).
use super::timing::{FRAME_TIMING_ENV_VAR, FrameTiming};
use crate::{DeviceFeatureRequest, GpuRequirements, present_timing::gpu_timer_features};
use anyhow::{Result, ensure};
use engine_core::{EngineApp, HostOutput, PreparedCapture};
use engine_project::Runtime;
use std::{ffi::OsString, path::PathBuf};

/// Environment variable naming the CSV file of a run: one row per tick.
const CSV_ENV_VAR: &str = "ENGINE_PROFILE_CSV";
/// Environment variable naming the Chrome trace file of a run, which needs the
/// `trace-export` feature of `engine-core`.
const TRACE_ENV_VAR: &str = "ENGINE_PROFILE_TRACE";

/// The runtime carries the checked window report to the runner. Even an empty
/// report means the environment was already processed before loading.
#[derive(bevy_ecs::prelude::Resource)]
struct StartupTiming {
    headless: bool,
    timing: FrameTiming,
}

fn environment(headless: bool) -> impl Fn(&str) -> Option<OsString> {
    move |name| {
        if headless && name == FRAME_TIMING_ENV_VAR {
            None
        } else {
            std::env::var_os(name)
        }
    }
}

fn destinations(variable: impl Fn(&str) -> Option<OsString>) -> [Option<PathBuf>; 3] {
    [CSV_ENV_VAR, TRACE_ENV_VAR, FRAME_TIMING_ENV_VAR].map(|name| {
        variable(name)
            .filter(|value| !value.to_string_lossy().trim().is_empty())
            .map(PathBuf::from)
    })
}

fn capture_error(error: engine_core::Error) -> anyhow::Error {
    anyhow::anyhow!("{error:#}").context(format!(
        "starting the {CSV_ENV_VAR}, {TRACE_ENV_VAR} and {FRAME_TIMING_ENV_VAR} capture"
    ))
}

fn frame_timing(path: Option<PathBuf>, file: Option<HostOutput>) -> FrameTiming {
    path.zip(file)
        .map_or_else(FrameTiming::default, |(path, file)| {
            FrameTiming::to_file(path, file)
        })
}

/// Opens the environment's capture outputs before `load` reads the project.
/// Return a fresh runtime from `load`, then configure it and pass it to
/// [`crate::run`] or its variants with the same `headless` setting. The runner
/// reuses these outputs, including a windowed frame report.
///
/// # Errors
///
/// Returns feature, file opening and alias errors before calling `load`.
/// Also propagates errors from `load` and [`PreparedCapture::attach`].
pub fn load_with_capture(
    headless: bool,
    load: impl FnOnce() -> Result<Runtime>,
) -> Result<Runtime> {
    let [csv, trace, timing] = destinations(environment(headless));
    let capture = PreparedCapture::new(csv.as_deref(), trace.as_deref(), timing.as_deref())
        .map_err(capture_error)?;
    let mut runtime = load()?;
    let app = runtime.app_mut();
    let file = capture.attach(app).map_err(capture_error)?;
    app.world_mut().insert_resource(StartupTiming {
        headless,
        timing: frame_timing(timing, file),
    });
    Ok(runtime)
}

fn request_gpu_time(app: &mut EngineApp) -> Result<()> {
    app.world_mut()
        .get_resource_or_insert_with(GpuRequirements::default)
        .request(
            DeviceFeatureRequest::new("engine-desktop frame capture").prefer(gpu_timer_features()),
        )?;
    Ok(())
}

/// Start the capture the environment asks for; unset or blank variables ask for none.
///
/// # Errors
///
/// Returns an error if a named file cannot be created, or a trace is asked from a
/// build without the feature.
pub(super) fn attach(app: &mut EngineApp, headless: bool) -> Result<FrameTiming> {
    if let Some(startup) = app.world_mut().remove_resource::<StartupTiming>() {
        ensure!(headless == startup.headless, "capture and run modes differ");
        if !startup.timing.is_on() && app.markers().capturing_gpu_time() {
            request_gpu_time(app)?;
        }
        return Ok(startup.timing);
    }
    attach_from(app, environment(headless))
}

pub(super) fn attach_from(
    app: &mut EngineApp,
    variable: impl Fn(&str) -> Option<OsString>,
) -> Result<FrameTiming> {
    let [csv, trace, timing] = destinations(variable);
    // The CSV has a GPU time column, so ask for it without `ENGINE_FRAME_TIMING`. An
    // adapter without timestamp queries still runs, with an empty column.
    if timing.is_none()
        && (csv.is_some() || (trace.is_none() && app.markers().capturing_gpu_time()))
    {
        request_gpu_time(app)?;
    }
    let file = app
        .start_capture_with_host_output(csv.as_deref(), trace.as_deref(), timing.as_deref())
        .map_err(capture_error)?;
    Ok(frame_timing(timing, file))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_live_frame_report_is_protected_from_a_native_capture_replacement() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("timing.json");
        let mut app = EngineApp::new();
        let mut timing = attach_from(&mut app, |name| {
            (name == FRAME_TIMING_ENV_VAR).then(|| path.clone().into_os_string())
        })
        .unwrap();
        let error = app.start_capture(Some(&path), None).unwrap_err();
        assert_eq!(error.kind(), engine_core::ErrorKind::InvalidInput);
        timing.finish(None).unwrap();
        let report: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(report["frames_presented"], 0);
        app.start_capture(Some(&path), None).unwrap();
        app.tick(0.1).unwrap();
        app.shutdown().unwrap();
        assert_eq!(std::fs::read_to_string(path).unwrap().lines().count(), 2);
    }

    #[test]
    fn csv_and_frame_timing_write_separate_reports_with_one_feature_request() {
        let directory = tempfile::tempdir().unwrap();
        let csv = directory.path().join("frames.csv");
        let report = directory.path().join("timing.json");
        let mut app = EngineApp::new();
        let mut timing = attach_from(&mut app, |name| match name {
            CSV_ENV_VAR => Some(csv.clone().into_os_string()),
            FRAME_TIMING_ENV_VAR => Some(report.clone().into_os_string()),
            _ => None,
        })
        .unwrap();
        let mut requests = app
            .world_mut()
            .remove_resource::<GpuRequirements>()
            .unwrap_or_default();
        timing.request_features(&mut requests).unwrap();
        assert_eq!(requests.requests().len(), 1);
        app.tick(0.1).unwrap();
        app.shutdown().unwrap();
        timing.finish(None).unwrap();
        assert_eq!(std::fs::read_to_string(csv).unwrap().lines().count(), 2);
        let report: serde_json::Value =
            serde_json::from_slice(&std::fs::read(report).unwrap()).unwrap();
        assert_eq!(report["frames_presented"], 0);
    }

    #[test]
    fn frame_timing_and_csv_must_have_distinct_destinations() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("output");
        std::fs::write(&file, b"keep").unwrap();
        let mut app = EngineApp::new();
        let result = attach_from(&mut app, |name| {
            matches!(name, CSV_ENV_VAR | "ENGINE_FRAME_TIMING")
                .then(|| file.clone().into_os_string())
        });
        assert!(result.is_err());
        assert_eq!(std::fs::read(&file).unwrap(), b"keep");
        assert!(!app.markers().enabled());
    }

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
    fn a_csv_capture_alone_asks_for_the_gpu_timer_features() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("run.csv");
        let mut app = EngineApp::new();
        attach_from(&mut app, |_| None).unwrap();
        assert!(app.world().get_resource::<GpuRequirements>().is_none());

        attach_from(&mut app, |name| {
            (name == CSV_ENV_VAR).then(|| file.clone().into_os_string())
        })
        .unwrap();
        let requirements = app.world().resource::<GpuRequirements>();
        assert_eq!(requirements.requests()[0].optional, gpu_timer_features());
        assert!(requirements.requests()[0].required.is_empty());
    }

    #[test]
    fn the_profiling_document_describes_the_capture() {
        let document = include_str!("../../../../docs/profiling.md");
        for part in [
            CSV_ENV_VAR,
            TRACE_ENV_VAR,
            "frame,frame_ms,cpu_ms,gpu_ms",
            "64 MiB",
            "trace-export",
        ] {
            assert!(document.contains(part), "docs/profiling.md lacks {part}");
        }
    }

    #[test]
    fn an_unwritable_environment_path_is_an_error_naming_the_variable() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("missing").join("run.csv");
        let mut app = EngineApp::new();
        let error = attach_from(&mut app, |name| {
            (name == CSV_ENV_VAR).then(|| file.clone().into_os_string())
        })
        .err()
        .unwrap();
        let text = format!("{error:#}");
        assert!(
            text.contains(CSV_ENV_VAR) && text.contains("run.csv"),
            "{text}"
        );
    }
}
