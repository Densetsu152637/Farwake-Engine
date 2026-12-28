//! File read time and decode time of each asset load. Loaders are free functions
//! without an app, so the log is process-wide. Off by default.

use super::EngineApp;
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

/// Most load records kept; the oldest is dropped first.
pub const MAX_LOAD_TIMINGS: usize = 4_096;

/// The timing of one asset load.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadTiming {
    /// The asset kind, such as `mesh` or `texture`.
    pub kind: &'static str,
    /// The file that was loaded.
    pub path: PathBuf,
    /// Time reading the file, in nanoseconds.
    pub read_ns: u64,
    /// Time decoding its bytes; zero when the read failed.
    pub decode_ns: u64,
    /// Whether read and decode both succeeded.
    pub succeeded: bool,
}

static ENABLED: AtomicBool = AtomicBool::new(false);
static CAPTURES: AtomicUsize = AtomicUsize::new(0);
static LOG: Mutex<VecDeque<LoadTiming>> = Mutex::new(VecDeque::new());

/// One automatic owner, released even if an app is dropped without shutdown.
pub(super) struct CaptureLoads;

impl CaptureLoads {
    pub(super) fn start() -> Self {
        CAPTURES.fetch_add(1, Ordering::Relaxed);
        Self
    }
}

impl Drop for CaptureLoads {
    fn drop(&mut self) {
        CAPTURES.fetch_sub(1, Ordering::Relaxed);
    }
}

fn log() -> MutexGuard<'static, VecDeque<LoadTiming>> {
    LOG.lock().unwrap_or_else(|e| e.into_inner())
}

impl EngineApp {
    /// Controls manual process-wide load timing (off by default). Every active
    /// file capture also holds its own request until it finishes or is dropped.
    pub fn set_load_timing(enabled: bool) {
        ENABLED.store(enabled, Ordering::Relaxed);
    }

    /// Whether loaders should measure source I/O and decoding.
    #[must_use]
    pub fn load_timing_enabled() -> bool {
        ENABLED.load(Ordering::Relaxed) || CAPTURES.load(Ordering::Relaxed) != 0
    }

    /// The kept load records, oldest first.
    #[must_use]
    pub fn load_timings() -> Vec<LoadTiming> {
        log().iter().cloned().collect()
    }

    /// Runs one asset load as its file read and its decode, recording both times
    /// while load timing is on.
    ///
    /// # Errors
    ///
    /// Returns the error of `read` or `decode` unchanged.
    pub fn timed_load<B, T, E>(
        kind: &'static str,
        path: &Path,
        read: impl FnOnce() -> Result<B, E>,
        decode: impl FnOnce(B) -> Result<T, E>,
    ) -> Result<T, E> {
        if !Self::load_timing_enabled() {
            return read().and_then(decode);
        }
        let started = Instant::now();
        let bytes = read();
        let read_time = started.elapsed();
        let mut decode_time = Duration::ZERO;
        let result = bytes.and_then(|bytes| {
            let started = Instant::now();
            let result = decode(bytes);
            decode_time = started.elapsed();
            result
        });
        Self::record_load_timing(kind, path, read_time, decode_time, result.is_ok());
        result
    }

    /// Records an already measured load in the bounded process log. For
    /// interleaved decoders, include only source I/O in `read_time` and exclude
    /// it from `decode_time`. Check [`Self::load_timing_enabled`] before measuring.
    pub fn record_load_timing(
        kind: &'static str,
        path: &Path,
        read_time: Duration,
        decode_time: Duration,
        succeeded: bool,
    ) {
        record(LoadTiming {
            kind,
            path: path.to_owned(),
            read_ns: nanos(read_time),
            decode_ns: nanos(decode_time),
            succeeded,
        });
    }
}

fn record(timing: LoadTiming) {
    let mut log = log();
    if log.len() >= MAX_LOAD_TIMINGS {
        log.pop_front();
    }
    log.push_back(timing);
}

fn nanos(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_timed_load_records_read_and_decode_time_apart() {
        EngineApp::set_load_timing(true);
        let path = Path::new("a_timed_load_records_read_and_decode_time_apart");
        let pause = Duration::from_millis(2);
        let value: Result<u32, ()> = EngineApp::timed_load(
            "mesh",
            path,
            || {
                std::thread::sleep(pause);
                Ok(1_u32)
            },
            |byte| Ok(byte + 1),
        );
        let failed: Result<(), ()> =
            EngineApp::timed_load("texture", path, || Err::<(), ()>(()), |()| Ok(()));

        assert_eq!(value, Ok(2));
        assert_eq!(failed, Err(()));
        let records: Vec<_> = EngineApp::load_timings()
            .into_iter()
            .filter(|t| t.path == path)
            .collect();
        assert_eq!(records.len(), 2);
        assert!(records[0].succeeded && records[0].read_ns >= nanos(pause));
        assert!(records[0].decode_ns < records[0].read_ns);
        assert!(!records[1].succeeded);
        assert_eq!(records[1].decode_ns, 0);
    }
}
