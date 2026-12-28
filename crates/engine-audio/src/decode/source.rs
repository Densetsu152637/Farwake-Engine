//! Use the decoder's existing file operations for both timed and untimed loads.
//! Symphonia owns its media source, so cloned handles share one optional clock.
use std::{
    fs::{File, Metadata},
    io::{self, Read, Seek, SeekFrom},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

#[derive(Default)]
struct Totals {
    read_ns: AtomicU64,
    payload: AtomicBool,
}

#[derive(Clone, Default)]
pub(super) struct ReadTimer(Option<Arc<Totals>>);

impl ReadTimer {
    pub(super) fn start() -> Self {
        Self(Some(Arc::default()))
    }

    pub(super) fn measure<T>(&self, operation: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
        let Some(totals) = &self.0 else {
            return operation();
        };
        let started = Instant::now();
        let result = operation();
        let ns = u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX);
        totals.read_ns.fetch_add(ns, Ordering::Relaxed);
        result
    }

    pub(super) fn split(&self, elapsed: Duration) -> (Duration, Duration) {
        let Some(totals) = &self.0 else {
            return (Duration::ZERO, Duration::ZERO);
        };
        let read = Duration::from_nanos(totals.read_ns.load(Ordering::Relaxed));
        let decode = if totals.payload.load(Ordering::Relaxed) {
            elapsed.saturating_sub(read)
        } else {
            Duration::ZERO
        };
        (read, decode)
    }
}

pub(super) struct SourceFile {
    file: File,
    timer: ReadTimer,
}

impl SourceFile {
    pub(super) fn open(path: &Path, timer: ReadTimer) -> io::Result<Self> {
        let file = timer.measure(|| File::open(path))?;
        Ok(Self { file, timer })
    }

    pub(super) fn metadata(&self) -> io::Result<Metadata> {
        self.timer.measure(|| self.file.metadata())
    }

    pub(super) fn try_clone(&self) -> io::Result<Self> {
        Ok(Self {
            file: self.timer.measure(|| self.file.try_clone())?,
            timer: self.timer.clone(),
        })
    }
}

impl Read for SourceFile {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let count = self.timer.measure(|| {
            #[cfg(test)]
            tests::before_read(out.len())?;
            self.file.read(out)
        })?;
        if count != 0
            && let Some(totals) = &self.timer.0
        {
            totals.payload.store(true, Ordering::Relaxed);
        }
        Ok(count)
    }
}

impl Seek for SourceFile {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.timer.measure(|| self.file.seek(position))
    }
}

#[cfg(test)]
mod tests;
