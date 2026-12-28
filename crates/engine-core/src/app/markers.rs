//! Game-added nested scopes and counters, recorded from any thread. Clock values
//! never enter simulation state.

use super::EngineApp;
use std::{
    cell::Cell,
    collections::BTreeMap,
    marker::PhantomData,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock,
        atomic::{AtomicU8, AtomicU32, Ordering},
    },
    time::Instant,
};

/// Most events a recorder holds between two [`Markers::take`] calls; later ones are
/// dropped and counted.
pub const MAX_MARKER_EVENTS: usize = 262_144;
/// Most distinct counter names a recorder holds; values of further names are dropped.
pub const MAX_COUNTERS: usize = 64;

const OFF: u8 = 0;
const MANUAL: u8 = 1;
const CSV: u8 = 2;
const TRACE: u8 = 4;
const EVENTS: u8 = MANUAL | TRACE;

mod gpu;
pub use gpu::GpuFrame;
static NEXT_THREAD: AtomicU32 = AtomicU32::new(1);
static EPOCH: OnceLock<Instant> = OnceLock::new();

thread_local! {
    static THREAD: Cell<u32> = const { Cell::new(0) };
    static DEPTH: Cell<u32> = const { Cell::new(0) };
}

/// What one [`MarkerEvent`] measured.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MarkerKind {
    /// A finished scope.
    Scope {
        /// Wall-clock length in nanoseconds.
        duration_ns: u64,
        /// Number of scopes already open on the thread when this one opened.
        depth: u32,
    },
    /// A counter value.
    Counter {
        /// The value set.
        value: f64,
    },
}

/// One recorded scope or counter value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarkerEvent {
    /// The name given by the caller.
    pub name: &'static str,
    /// Small process-unique number of the recording thread.
    pub thread: u32,
    /// Start of a scope, or the time a counter was set, in nanoseconds since the
    /// first use of any recorder.
    pub at_ns: u64,
    /// Scope or counter data.
    pub kind: MarkerKind,
}

/// Everything recorded since the previous [`Markers::take`].
#[derive(Debug, Clone, Default)]
pub struct MarkerCapture {
    /// Events in the order they finished.
    pub events: Vec<MarkerEvent>,
    /// Names of the recording threads by [`MarkerEvent::thread`].
    pub threads: BTreeMap<u32, String>,
    /// Events left out because the buffer was full.
    pub dropped: u64,
}

#[derive(Default)]
struct Data {
    manual: Recorder,
    files: Recorder,
    generation: u64,
    gpu: gpu::Samples,
}

#[derive(Default)]
struct Recorder {
    capture: MarkerCapture,
    /// Latest value of each counter, in the order the names first appeared.
    counters: Vec<(&'static str, f64)>,
}

impl Recorder {
    fn counter(&mut self, name: &'static str, value: f64, at: Option<Instant>) {
        if let Some(entry) = self.counters.iter_mut().find(|(n, _)| *n == name) {
            entry.1 = value;
        } else if self.counters.len() < MAX_COUNTERS {
            self.counters.push((name, value));
        }
        if let Some(at) = at {
            push(&mut self.capture, name, at, MarkerKind::Counter { value });
        }
    }
}

#[derive(Default)]
struct State {
    mode: AtomicU8,
    data: Mutex<Data>,
}

/// A cheap, thread-safe handle to one app's markers and counters, from
/// [`EngineApp::markers`]. Off by default: every call is then one atomic load, with
/// no clock read, entry or allocation.
#[derive(Clone, Default)]
pub struct Markers(Arc<State>);

/// Dropping an open scope records it on the thread where it started.
///
/// Each thread tracks its own nesting depth. Send a clone of [`Markers`]
/// to another thread and open a new scope there.
///
/// ```compile_fail,E0277
/// let scope = engine_core::Markers::default().scope("load");
/// std::thread::spawn(move || drop(scope));
/// ```
#[must_use = "the scope ends when this guard is dropped"]
pub struct MarkerScope {
    recording: Option<OpenScope>,
    // DEPTH and the thread identity used by Drop are thread-local.
    _thread_bound: PhantomData<*const ()>,
}

struct OpenScope {
    markers: Markers,
    name: &'static str,
    start: Instant,
    depth: u32,
    manual: bool,
    trace: Option<u64>,
}

impl Markers {
    /// Turns manual recording on or off independently of file captures.
    /// Previously recorded manual data stays available through [`Self::take`].
    pub fn set_enabled(&self, enabled: bool) {
        if enabled {
            self.0.mode.fetch_or(MANUAL, Ordering::Relaxed);
        } else {
            self.0.mode.fetch_and(!MANUAL, Ordering::Relaxed);
        }
    }

    pub(super) fn begin_capture(&self, csv: bool, trace: bool) {
        let mut data = self.data();
        data.generation = data.generation.wrapping_add(1);
        let mode = (if csv { CSV } else { OFF }) | (if trace { TRACE } else { OFF });
        self.0.mode.fetch_or(mode, Ordering::Relaxed);
    }

    pub(super) fn end_capture(&self) -> MarkerCapture {
        let mut data = self.data();
        self.0.mode.fetch_and(MANUAL, Ordering::Relaxed);
        data.gpu = gpu::Samples::default();
        std::mem::take(&mut data.files).capture
    }

    /// Whether counters are recorded.
    #[must_use]
    pub fn enabled(&self) -> bool {
        self.mode() != OFF
    }

    fn mode(&self) -> u8 {
        self.0.mode.load(Ordering::Relaxed)
    }

    fn data(&self) -> MutexGuard<'_, Data> {
        self.0.data.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Opens a scope that ends when the guard drops. Scopes nest by thread.
    pub fn scope(&self, name: &'static str) -> MarkerScope {
        let mode = self.mode();
        let recording = (mode & EVENTS != 0).then(|| {
            let trace = (mode & TRACE != 0).then(|| self.data().generation);
            let depth = DEPTH.get();
            DEPTH.set(depth + 1);
            OpenScope {
                markers: self.clone(),
                name,
                start: now(),
                depth,
                manual: mode & MANUAL != 0,
                trace,
            }
        });
        MarkerScope {
            recording,
            _thread_bound: PhantomData,
        }
    }

    /// Sets the current value of a counter. Non-finite values are ignored.
    pub fn counter(&self, name: &'static str, value: f64) {
        let mode = self.mode();
        if mode == OFF || !value.is_finite() {
            return;
        }
        let mut data = self.data();
        let mode = self.mode();
        let at = (mode & EVENTS != 0).then(now);
        if mode & MANUAL != 0 {
            data.manual.counter(name, value, at);
        }
        if mode & (CSV | TRACE) != 0 {
            data.files
                .counter(name, value, at.filter(|_| mode & TRACE != 0));
        }
    }

    /// The latest value of every counter, in the order the names first appeared.
    #[must_use]
    pub fn counters(&self) -> Vec<(&'static str, f64)> {
        let data = self.data();
        if self.mode() & (CSV | TRACE) != 0 {
            data.files.counters.clone()
        } else {
            data.manual.counters.clone()
        }
    }

    /// Removes and returns manually recorded events, leaving a file trace intact.
    #[must_use]
    pub fn take(&self) -> MarkerCapture {
        std::mem::take(&mut self.data().manual.capture)
    }

    /// Allocated room of the event buffer.
    #[must_use]
    pub fn buffer_capacity(&self) -> usize {
        let data = self.data();
        data.manual.capture.events.capacity() + data.files.capture.events.capacity()
    }
}

impl Drop for MarkerScope {
    fn drop(&mut self) {
        let Some(OpenScope {
            markers,
            name,
            start,
            depth,
            manual,
            trace,
        }) = self.recording.take()
        else {
            return;
        };
        DEPTH.set(depth);
        let duration_ns = nanos(start.elapsed());
        let kind = MarkerKind::Scope { duration_ns, depth };
        let mut data = markers.data();
        if manual {
            push(&mut data.manual.capture, name, start, kind);
        }
        if trace == Some(data.generation) && markers.mode() & TRACE != 0 {
            push(&mut data.files.capture, name, start, kind);
        }
    }
}

impl EngineApp {
    /// This app's marker and counter recorder, for systems and worker threads.
    #[must_use]
    pub fn markers(&self) -> Markers {
        self.markers.clone()
    }
}

fn push(capture: &mut MarkerCapture, name: &'static str, at: Instant, kind: MarkerKind) {
    if capture.events.len() >= MAX_MARKER_EVENTS {
        capture.dropped = capture.dropped.saturating_add(1);
        return;
    }
    let thread = thread_number();
    capture.threads.entry(thread).or_insert_with(|| {
        std::thread::current()
            .name()
            .map_or_else(|| format!("thread {thread}"), str::to_owned)
    });
    let epoch = *EPOCH.get_or_init(|| at);
    capture.events.push(MarkerEvent {
        name,
        thread,
        at_ns: nanos(at.saturating_duration_since(epoch)),
        kind,
    });
}

/// The current time, fixing the epoch before the first measured start.
fn now() -> Instant {
    let now = Instant::now();
    EPOCH.get_or_init(|| now);
    now
}

fn thread_number() -> u32 {
    THREAD.with(|thread| {
        if thread.get() == 0 {
            thread.set(NEXT_THREAD.fetch_add(1, Ordering::Relaxed));
        }
        thread.get()
    })
}

fn nanos(duration: std::time::Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_scopes_and_counters_from_worker_threads_appear_in_a_capture() {
        let mut app = EngineApp::new();
        app.markers().set_enabled(true);
        let markers = app.markers();
        app.schedule_mut(crate::Stage::Update).add_systems(move || {
            std::thread::scope(|scope| {
                let worker = std::thread::Builder::new().name("game-worker".into());
                let markers = markers.clone();
                worker
                    .spawn_scoped(scope, move || {
                        let _outer = markers.scope("outer");
                        let _inner = markers.scope("inner");
                        markers.counter("enemies", 3.0);
                    })
                    .unwrap();
            });
        });
        app.tick(0.1).unwrap();

        let capture = app.markers().take();
        let find = |name: &str| *capture.events.iter().find(|e| e.name == name).unwrap();
        let (outer, inner, enemies) = (find("outer"), find("inner"), find("enemies"));
        assert_eq!(capture.threads[&outer.thread], "game-worker");
        assert_eq!(inner.thread, outer.thread);
        assert_eq!(enemies.thread, outer.thread);
        assert_eq!(enemies.kind, MarkerKind::Counter { value: 3.0 });
        let (
            MarkerKind::Scope {
                duration_ns: long,
                depth: 0,
            },
            MarkerKind::Scope {
                duration_ns: short,
                depth: 1,
            },
        ) = (outer.kind, inner.kind)
        else {
            panic!("unexpected nesting: {outer:?} {inner:?}");
        };
        assert!(inner.at_ns >= outer.at_ns);
        assert!(inner.at_ns + short <= outer.at_ns + long);
        assert_eq!(app.markers().counters(), [("enemies", 3.0)]);
        app.shutdown().unwrap();
    }

    #[test]
    fn a_disabled_profiler_records_no_entry_and_grows_no_buffer() {
        let mut app = EngineApp::new();
        let markers = app.markers();
        for _ in 0..1_000 {
            let _scope = markers.scope("work");
            markers.counter("enemies", 1.0);
            markers.gpu_frame_time(5);
        }
        app.tick(0.1).unwrap();

        assert!(!markers.enabled());
        assert!(markers.counters().is_empty());
        assert_eq!(markers.buffer_capacity(), 0);
        let capture = markers.take();
        assert!(capture.events.is_empty() && capture.threads.is_empty());
        app.shutdown().unwrap();
    }
}
