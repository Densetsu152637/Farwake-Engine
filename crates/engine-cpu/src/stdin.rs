//! The standard input of a process without a read left pending on it.
//!
//! On Windows the programs that a process starts inherit its standard input, and libraries look at
//! its handle. While a synchronous read of a pipe is pending, every other use of that pipe waits for
//! it, so such a program can hang at its start until a byte arrives.
use std::io::Read;

/// Standard input for a thread of its own: a read waits for bytes as usual, but on Windows no read
/// of the handle is pending while it waits. It bypasses the buffer of [`std::io::stdin`]. On Windows
/// standard input must be a pipe.
#[must_use]
pub fn idle_stdin() -> Box<dyn Read + Send> {
    #[cfg(windows)]
    let input = windows::PolledPipe::default();
    #[cfg(not(windows))]
    let input = std::io::stdin();
    Box::new(input)
}

#[cfg(windows)]
mod windows {
    use crate::windows_ffi::pipe_bytes_available;
    use std::fs::File;
    use std::io::{self, Read};
    use std::os::windows::io::AsHandle;
    use std::time::Duration;

    /// How long a read sleeps before it looks for bytes again.
    const POLL: Duration = Duration::from_millis(2);

    /// Reads a pipe only when bytes are there; without a file, standard input.
    #[derive(Default)]
    pub(super) struct PolledPipe(Option<File>);

    impl Read for PolledPipe {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if buffer.is_empty() {
                return Ok(0);
            }
            let pipe = match &mut self.0 {
                Some(pipe) => pipe,
                empty => empty.insert(File::from(io::stdin().as_handle().try_clone_to_owned()?)),
            };
            loop {
                match pipe_bytes_available(pipe.as_handle()) {
                    Ok(0) => std::thread::sleep(POLL),
                    Ok(available) => {
                        let length = buffer.len().min(available as usize);
                        return pipe.read(&mut buffer[..length]);
                    }
                    // The writer is gone and nothing is left.
                    Err(error) if error.kind() == io::ErrorKind::BrokenPipe => return Ok(0),
                    Err(error) => return Err(error),
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::io::Write;
        use std::os::windows::io::OwnedHandle;
        use std::sync::mpsc::channel;

        #[test]
        fn a_waiting_stdin_poll_leaves_no_read_pending_on_the_pipe() {
            let (reader, mut writer) = io::pipe().unwrap();
            let reader = File::from(OwnedHandle::from(reader));
            let other = reader.try_clone().unwrap();
            let (read, reads) = channel();
            std::thread::spawn(move || {
                let mut pipe = PolledPipe(Some(reader));
                let mut buffer = [0; 16];
                loop {
                    let count = pipe.read(&mut buffer).unwrap();
                    read.send(buffer[..count].to_vec()).unwrap();
                    if count == 0 {
                        break;
                    }
                }
            });
            std::thread::sleep(Duration::from_millis(200));
            // With a read pending on the pipe this question would wait until a byte arrives.
            let (asked, answer) = channel();
            std::thread::spawn(move || asked.send(other.metadata().is_ok()));
            let wait = Duration::from_secs(10);
            assert!(answer.recv_timeout(wait).is_ok(), "the pipe is busy");
            writer.write_all(b"frame").unwrap();
            assert_eq!(reads.recv_timeout(wait).unwrap(), b"frame");
            drop(writer);
            assert_eq!(reads.recv_timeout(wait).unwrap(), b"");
        }
    }
}
