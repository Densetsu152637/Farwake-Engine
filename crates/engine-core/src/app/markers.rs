//! Game-added nested scopes and counters, recorded from any thread. Clock values
//! never enter simulation state.

use super::EngineApp;
use std::{
    cell::Cell,
    collections::BTreeMap,
    marker::PhantomData,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock,
        atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering},
    },
    time::Instant,
};

/// Most events a recorder holds between two [`Markers::take`] calls; later ones are
/// dropped and counted.
pub const MAX_MARKER_EVENTS: usize = 262_144;
/// Most distinct counter names a recorder holds; values of further names are dropped.
pub const MAX_COUNTERS: usize = 64;

const OFF: u8 = 0;
const COUNTERS: u8 = 1;
const EVENTS: u8 = 2;

/// GPU frame time published by the host, in nanoseconds; zero means none.
static HOST_GPU_NS: AtomicU64 = AtomicU64::new(0);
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
    capture: MarkerCapture,
    /// Latest value of each counter, in the order the names first appeared.
    counters: Vec<(&'static str, f64)>,
    gpu_ns: Option<u64>,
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
    recording: Option<(Markers, &'static str, Instant, u32)>,
    // DEPTH and the thread identity used by Drop are thread-local.
    _thread_bound: PhantomData<*const ()>,
}

impl Markers {
    /// Turns recording of scopes and counters on or off. Recorded data stays.
    pub fn set_enabled(&self, enabled: bool) {
        let mode = if enabled { EVENTS } else { OFF };
        self.0.mode.store(mode, Ordering::Relaxed);
    }

    /// Records counter values without keeping events, unless events are already on.
    pub(crate) fn enable_counters(&self) {
        self.0.mode.fetch_max(COUNTERS, Ordering::Relaxed);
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
        let recording = (self.mode() == EVENTS).then(|| {
            let depth = DEPTH.get();
            DEPTH.set(depth + 1);
            (self.clone(), name, now(), depth)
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
        let at = now();
        let mut data = self.data();
        if let Some(entry) = data.counters.iter_mut().find(|(n, _)| *n == name) {
            entry.1 = value;
        } else if data.counters.len() < MAX_COUNTERS {
            data.counters.push((name, value));
        }
        if mode == EVENTS {
            push(&mut data.capture, name, at, MarkerKind::Counter { value });
        }
    }

    /// The latest value of every counter, in the order the names first appeared.
    #[must_use]
    pub fn counters(&self) -> Vec<(&'static str, f64)> {
        self.data().counters.clone()
    }

    /// Gives the GPU time of a finished frame to the next captured CSV row.
    pub fn gpu_frame_time(&self, nanoseconds: u64) {
        if self.enabled() {
            self.data().gpu_ns = Some(nanoseconds);
        }
    }

    /// The GPU time not yet used by a CSV row, from this recorder or the host.
    pub(crate) fn take_gpu_time(&self) -> Option<u64> {
        let own = self.data().gpu_ns.take();
        own.or_else(|| Some(HOST_GPU_NS.swap(0, Ordering::Relaxed)).filter(|&ns| ns != 0))
    }

    /// Removes and returns the recorded events.
    #[must_use]
    pub fn take(&self) -> MarkerCapture {
        std::mem::take(&mut self.data().capture)
    }

    /// Allocated room of the event buffer.
    #[must_use]
    pub fn buffer_capacity(&self) -> usize {
        self.data().capture.events.capacity()
    }
}

impl Drop for MarkerScope {
    fn drop(&mut self) {
        let Some((markers, name, start, depth)) = self.recording.take() else {
            return;
        };
        DEPTH.set(depth);
        let duration_ns = nanos(start.elapsed());
        push(
            &mut markers.data().capture,
            name,
            start,
            MarkerKind::Scope { duration_ns, depth },
        );
    }
}

impl EngineApp {
    /// This app's marker and counter recorder, for systems and worker threads.
    #[must_use]
    pub fn markers(&self) -> Markers {
        self.markers.clone()
    }

    /// Lets the host that measures GPU frames hand the latest time to the running
    /// capture, which writes it in its next CSV row.
    pub fn publish_gpu_frame_time(nanoseconds: u64) {
        HOST_GPU_NS.store(nanoseconds, Ordering::Relaxed);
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
