//! Chrome Trace Event Format, as read by `chrome://tracing` and Perfetto.

use crate::app::markers::{MarkerCapture, MarkerKind};
use serde_json::{Value, json};
use std::io::{self, Write};

const HEAD: &str = "{\"displayTimeUnit\":\"ms\",\"traceEvents\":[";
/// Room kept for the closing brackets and the omitted-event count.
const TAIL_ROOM: u64 = 128;

/// Writes thread names first, then the events, stopping before `cap` bytes.
pub(super) fn write(mut writer: impl Write, capture: &MarkerCapture, cap: u64) -> io::Result<()> {
    let names = capture.threads.iter().map(|(&thread, name)| {
        json!({"name": "thread_name", "ph": "M", "pid": 1, "tid": thread,
               "args": {"name": name}})
    });
    let events = capture.events.iter().map(|event| {
        let ts = event.at_ns as f64 / 1e3;
        match event.kind {
            MarkerKind::Scope { duration_ns, .. } => json!({
                "name": event.name, "ph": "X", "pid": 1, "tid": event.thread,
                "ts": ts, "dur": duration_ns as f64 / 1e3,
            }),
            MarkerKind::Counter { value } => json!({
                "name": event.name, "ph": "C", "pid": 1, "tid": event.thread,
                "ts": ts, "args": {"value": value},
            }),
        }
    });
    writer.write_all(HEAD.as_bytes())?;
    let mut written = HEAD.len() as u64;
    let mut kept = 0_usize;
    let mut omitted = capture.dropped;
    for value in names.chain(events) {
        let text = Value::to_string(&value);
        let size = text.len() as u64 + 1;
        if written + size + TAIL_ROOM > cap {
            omitted += 1;
            continue;
        }
        if kept > 0 {
            writer.write_all(b",")?;
        }
        writer.write_all(text.as_bytes())?;
        written += size;
        kept += 1;
    }
    write!(writer, "],\"otherData\":{{\"omittedEvents\":{omitted}}}}}")?;
    writer.flush()
}
