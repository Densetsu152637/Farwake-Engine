//! Streams one CSV row per frame and, with the `trace-export` feature, writes the
//! recorded markers as a Chrome trace when the app shuts down. Paths come from the
//! host (flags or the environment), never from project files.

use super::{EngineApp, loads::CaptureLoads, markers::Markers};
use crate::{Error, ErrorKind, Result};
use std::{
    fs::File,
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tracing::warn;

mod outputs;
pub use outputs::HostOutput;
pub(super) use outputs::HostOutputs;
#[cfg(feature = "trace-export")]
mod trace;

/// Size cap of each written file, the CSV and the trace: 64 MiB.
pub const CAPTURE_SIZE_CAP: u64 = 64 * 1024 * 1024;

/// Capture files opened before an app exists, with load timing held for the
/// whole startup interval. Dropping this value releases the files and timing.
#[must_use]
pub struct PreparedCapture {
    outputs: [Option<outputs::Output>; 3],
    loads: Option<CaptureLoads>,
}

/// The open outputs of one capture.
pub(super) struct Capture {
    csv: Option<Csv>,
    trace: Option<(PathBuf, File)>,
    cap: u64,
    recording: Option<Markers>,
    _loads: CaptureLoads,
}

struct Csv {
    path: PathBuf,
    writer: BufWriter<File>,
    written: u64,
    /// Counter columns, fixed by the first row.
    columns: Option<Vec<&'static str>>,
    last_row: Option<Instant>,
    rows_omitted: u64,
    error: Option<io::Error>,
}

impl EngineApp {
    /// Starts capturing into the given files, replacing and finishing an earlier
    /// capture. The CSV gets one row per tick as the app runs; the trace is written
    /// by [`EngineApp::shutdown`]. Each file stops growing at
    /// 64 MiB. Both paths `None` does
    /// nothing. Counters, load timing and trace events are enabled for the
    /// lifetime of the capture independently of manual recording.
    ///
    /// # Errors
    ///
    /// Returns an [`ErrorKind::InvalidInput`] error if a file cannot be created,
    /// if two destinations identify the same file, or
    /// if a trace path is given to a build without the `trace-export` feature, and
    /// the write error of an earlier capture.
    pub fn start_capture(&mut self, csv: Option<&Path>, trace: Option<&Path>) -> Result<()> {
        self.start_capture_with_host_output(csv, trace, None)
            .map(drop)
    }

    /// Starts [`Self::start_capture`] together with an optional output for the
    /// host (for example a window's frame timing report). Returns a writer
    /// that reserves its file across capture replacements until dropped.
    /// Without a CSV or trace path an existing capture stays active.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Self::start_capture`]. All destinations are
    /// checked by open handle, including host writers still alive on this app,
    /// before any destination is truncated.
    pub fn start_capture_with_host_output(
        &mut self,
        csv: Option<&Path>,
        trace: Option<&Path>,
        host: Option<&Path>,
    ) -> Result<Option<HostOutput>> {
        self.start_capped_capture(csv, trace, host, CAPTURE_SIZE_CAP)
    }

    fn start_capped_capture(
        &mut self,
        csv: Option<&Path>,
        trace: Option<&Path>,
        host: Option<&Path>,
        cap: u64,
    ) -> Result<Option<HostOutput>> {
        if csv.is_none() && trace.is_none() {
            return self.host_outputs.host_only(host, self.capture.as_deref());
        }
        check_trace_support(trace)?;
        self.finish_capture()?;
        let prepared = PreparedCapture::open(&mut self.host_outputs, [csv, trace, host])?;
        prepared.install(self, cap)
    }

    /// Flushes the CSV, writes the trace and closes both. Does nothing without a
    /// capture.
    pub(super) fn finish_capture(&mut self) -> Result<()> {
        match self.capture.take() {
            Some(capture) => capture.finish(),
            None => Ok(()),
        }
    }

    /// Adds the finished frame to the CSV.
    pub(super) fn capture_frame(&mut self, cpu: Duration) {
        let tick = self.time().tick;
        if let Some(capture) = &mut self.capture
            && let Some(csv) = &mut capture.csv
        {
            csv.frame(&self.markers, tick, cpu, capture.cap);
        }
    }
}

fn check_trace_support(trace: Option<&Path>) -> Result<()> {
    if trace.is_some() && !cfg!(feature = "trace-export") {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "trace export needs the trace-export feature of engine-core",
        ));
    }
    Ok(())
}

impl PreparedCapture {
    /// Opens and checks the outputs together, then starts timing loads if the
    /// CSV or trace is requested. A host report alone does not enable timing.
    /// New files may be created, but existing files are truncated only on attachment.
    ///
    /// # Errors
    ///
    /// Returns the destination and feature errors of
    /// [`EngineApp::start_capture_with_host_output`].
    pub fn new(csv: Option<&Path>, trace: Option<&Path>, host: Option<&Path>) -> Result<Self> {
        check_trace_support(trace)?;
        Self::open(&mut HostOutputs::default(), [csv, trace, host])
    }

    fn open(live: &mut HostOutputs, paths: [Option<&Path>; 3]) -> Result<Self> {
        let outputs = live.open(paths)?;
        let [csv, trace, _] = &outputs;
        let loads = (csv.is_some() || trace.is_some()).then(CaptureLoads::start);
        Ok(Self { outputs, loads })
    }

    /// Moves these files and the load timing request onto the new app without
    /// reopening any paths. Returns the host writer, if requested.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorKind::InvalidState`] if the app already has live outputs,
    /// or [`ErrorKind::InvalidInput`] if a file cannot be truncated.
    /// Use [`EngineApp::start_capture_with_host_output`] for replacements.
    pub fn attach(self, app: &mut EngineApp) -> Result<Option<HostOutput>> {
        if app.capture.is_some() || !app.host_outputs.live().is_empty() {
            return Err(Error::new(
                ErrorKind::InvalidState,
                "startup capture needs an app without live outputs",
            ));
        }
        self.install(app, CAPTURE_SIZE_CAP)
    }

    fn install(self, app: &mut EngineApp, cap: u64) -> Result<Option<HostOutput>> {
        outputs::truncate(&self.outputs)?;
        let [csv, trace, host] = self.outputs;
        if let Some(loads) = self.loads {
            let csv = csv.map(|(path, file)| Csv {
                writer: BufWriter::new(file),
                path,
                written: 0,
                columns: None,
                last_row: None,
                rows_omitted: 0,
                error: None,
            });
            app.markers.begin_capture(csv.is_some(), trace.is_some());
            app.capture = Some(Box::new(Capture {
                csv,
                trace,
                cap,
                recording: Some(app.markers.clone()),
                _loads: loads,
            }));
        }
        Ok(host.map(|output| app.host_outputs.register(output)))
    }
}

fn write_error(path: &Path, error: &io::Error) -> Error {
    Error::new(
        ErrorKind::External,
        format!("writing the capture file {}: {error}", path.display()),
    )
}

impl Drop for Capture {
    fn drop(&mut self) {
        if let Some(markers) = self.recording.take() {
            markers.end_capture();
        }
    }
}

impl Capture {
    fn finish(mut self) -> Result<()> {
        let events = self
            .recording
            .take()
            .map(|markers| markers.end_capture())
            .unwrap_or_default();
        let mut result = Ok(());
        if let Some(mut csv) = self.csv.take() {
            if csv.rows_omitted > 0 {
                warn!(rows = csv.rows_omitted, "CSV capture reached its size cap");
            }
            let error = csv.error.take().or_else(|| csv.writer.flush().err());
            if let Some(error) = error {
                result = Err(write_error(&csv.path, &error));
            }
        }
        if let Some((path, file)) = self.trace.take() {
            #[cfg(feature = "trace-export")]
            {
                let written = trace::write(BufWriter::new(file), &events, self.cap);
                if let Err(error) = written {
                    result = Err(write_error(&path, &error));
                }
            }
            #[cfg(not(feature = "trace-export"))]
            let _ = (path, file, events);
        }
        result
    }
}

impl Csv {
    fn frame(&mut self, markers: &Markers, tick: u64, cpu: Duration, cap: u64) {
        let now = Instant::now();
        let frame = self.last_row.map_or(cpu, |last| now.duration_since(last));
        self.last_row = Some(now);
        let gpu = markers.take_gpu_time();
        if self.error.is_some() || self.rows_omitted > 0 {
            self.rows_omitted += 1;
            return;
        }
        let counters = markers.counters();
        let mut text = String::new();
        let columns = self.columns.get_or_insert_with(|| {
            text.push_str("frame,frame_ms,cpu_ms,gpu_ms");
            for (name, _) in &counters {
                text.push(',');
                text.push_str(&field(name));
            }
            text.push_str(",other\n");
            counters.iter().map(|(name, _)| *name).collect()
        });
        let gpu = gpu.map_or_else(String::new, |ns| format!("{:.6}", ns as f64 / 1e6));
        text.push_str(&format!(
            "{tick},{:.6},{:.6},{gpu}",
            frame.as_secs_f64() * 1e3,
            cpu.as_secs_f64() * 1e3,
        ));
        for column in columns.iter() {
            text.push(',');
            if let Some((_, value)) = counters.iter().find(|(name, _)| name == column) {
                text.push_str(&value.to_string());
            }
        }
        // Counters that appeared after the header was written.
        let other: Vec<String> = counters
            .iter()
            .filter(|(name, _)| !columns.contains(name))
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        text.push(',');
        text.push_str(&field(&other.join(";")));
        text.push('\n');
        let size = text.len() as u64;
        if self.written + size > cap {
            self.rows_omitted += 1;
            return;
        }
        self.written += size;
        if let Err(error) = self.writer.write_all(text.as_bytes()) {
            self.error = Some(error);
        }
    }
}

/// One CSV field, quoted when it holds a separator, a quote or a line break.
fn field(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests;
