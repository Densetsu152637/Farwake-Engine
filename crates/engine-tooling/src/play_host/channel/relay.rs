//! Drain game stdout independently of the launcher's potentially blocked
//! output handle. One writer serves the process, even across Play restarts.
use super::output::GameOutput;
use std::io;
use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

pub(super) const CHUNK_BYTES: usize = 8192;
/// One MiB across all pending generations, plus the chunk being written.
const QUEUE_CAPACITY: usize = 1024 * 1024 / CHUNK_BYTES;
const FLUSH_TIMEOUT: Duration = Duration::from_millis(100);

/// Only the writer takes this lock. Each generation has separate UTF-8
/// state, so even interleaved output cannot complete another game's text.
type Destination = Arc<Mutex<GameOutput>>;

struct Chunk {
    destination: Destination,
    bytes: Box<[u8]>,
    finished: Option<SyncSender<()>>,
}

#[derive(Clone)]
pub(crate) struct OutputRelay {
    queue: SyncSender<Chunk>,
    destination: Destination,
}

impl OutputRelay {
    pub(crate) fn stdout() -> io::Result<Self> {
        static WRITER: Mutex<Option<SyncSender<Chunk>>> = Mutex::new(None);
        let mut writer = WRITER.lock().unwrap_or_else(PoisonError::into_inner);
        let queue = match writer.as_ref() {
            Some(queue) => queue.clone(),
            None => {
                let queue = start_writer()?;
                *writer = Some(queue.clone());
                queue
            }
        };
        Ok(Self {
            queue,
            destination: Arc::new(Mutex::new(GameOutput::stdout())),
        })
    }

    #[cfg(test)]
    pub(crate) fn isolated(sink: impl io::Write + Send + 'static) -> Self {
        Self {
            queue: start_writer().unwrap(),
            destination: Arc::new(Mutex::new(GameOutput::from(sink))),
        }
    }

    /// Counts bytes that could not be queued. Never block the decoder.
    pub(super) fn forward(&self, bytes: &[u8]) -> u64 {
        let mut dropped = 0;
        for chunk in bytes.chunks(CHUNK_BYTES) {
            if self
                .queue
                .try_send(Chunk {
                    destination: self.destination.clone(),
                    bytes: chunk.into(),
                    finished: None,
                })
                .is_err()
            {
                dropped += chunk.len() as u64;
            }
        }
        dropped
    }

    /// Give the normal writer a chance to flush at EOF. A blocked launcher
    /// must never hold the generation open indefinitely.
    pub(super) fn finish(self) {
        let (finished, done) = sync_channel(1);
        if self
            .queue
            .try_send(Chunk {
                destination: self.destination,
                bytes: Box::default(),
                finished: Some(finished),
            })
            .is_ok()
        {
            let _ = done.recv_timeout(FLUSH_TIMEOUT);
        }
    }
}

fn start_writer() -> io::Result<SyncSender<Chunk>> {
    let (queue, chunks) = sync_channel::<Chunk>(QUEUE_CAPACITY);
    thread::Builder::new()
        .name("play-launcher-output".into())
        .spawn(move || {
            for chunk in chunks {
                let mut sink = chunk
                    .destination
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                if let Some(finished) = chunk.finished {
                    sink.finish(&[]);
                    let _ = finished.try_send(());
                } else {
                    sink.forward(&chunk.bytes);
                }
            }
        })?;
    Ok(queue)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct RecordThread(SyncSender<thread::ThreadId>);
    impl io::Write for RecordThread {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.try_send(thread::current().id()).unwrap();
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn separate_launcher_generations_use_the_same_writer_thread() {
        let (record, written) = sync_channel(2);
        for _ in 0..2 {
            let mut output = OutputRelay::stdout().unwrap();
            // Replace only this generation's destination, keeping the normal
            // process writer selected by stdout().
            output.destination =
                Arc::new(Mutex::new(GameOutput::from(RecordThread(record.clone()))));
            assert_eq!(output.forward(b"test"), 0);
            output.finish();
        }
        let first = written.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_ne!(first, thread::current().id());
        assert_eq!(first, written.recv_timeout(Duration::from_secs(2)).unwrap());
    }
}
