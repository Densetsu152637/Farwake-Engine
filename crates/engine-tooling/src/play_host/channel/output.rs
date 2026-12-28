//! Game output is a byte stream. Only a terminal that requires UTF-8 needs
//! conversion, including when a character spans two reads from the child.
use std::io::{self, ErrorKind, IsTerminal, Write};

pub(crate) struct GameOutput {
    sink: Box<dyn Write + Send>,
    /// None preserves all bytes. Some holds an incomplete UTF-8 suffix.
    text: Option<Vec<u8>>,
}

impl<W: Write + Send + 'static> From<W> for GameOutput {
    fn from(sink: W) -> Self {
        Self {
            sink: Box::new(sink),
            text: None,
        }
    }
}

impl GameOutput {
    pub(crate) fn stdout() -> Self {
        let stdout = io::stdout();
        // Rust's line buffer can accept an invalid byte but fail on flush,
        // when it is too late to tell how much reached a Windows console.
        if cfg!(windows) && stdout.is_terminal() {
            Self::console(stdout)
        } else {
            Self::from(stdout)
        }
    }

    pub(super) fn console(sink: impl Write + Send + 'static) -> Self {
        Self {
            text: Some(Vec::new()),
            ..Self::from(sink)
        }
    }

    pub(super) fn forward(&mut self, bytes: &[u8]) {
        if let Err(error) = self.write_chunk(bytes).and_then(|()| self.sink.flush()) {
            // Continue draining and decoding frames even after stdout closes.
            tracing::warn!(%error, "cannot forward play output");
            *self = Self::from(io::sink());
        }
    }

    pub(super) fn finish(&mut self, bytes: &[u8]) {
        self.forward(bytes);
        if self.text.take().is_some_and(|suffix| !suffix.is_empty()) {
            self.forward("\u{fffd}".as_bytes());
        }
    }

    fn write_chunk(&mut self, mut bytes: &[u8]) -> io::Result<()> {
        while self.text.is_none() && !bytes.is_empty() {
            match self.sink.write(bytes) {
                Ok(0) => return Err(ErrorKind::WriteZero.into()),
                Ok(n) => bytes = &bytes[n..],
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                // A writer may have accepted the prefix already. Only retry
                // the unconsumed suffix when it requires valid UTF-8.
                Err(e) if e.kind() == ErrorKind::InvalidData => self.text = Some(Vec::new()),
                Err(e) => return Err(e),
            }
        }
        if let Some(text) = &mut self.text {
            text.extend_from_slice(bytes);
            let end = complete_prefix(text);
            self.sink
                .write_all(String::from_utf8_lossy(&text[..end]).as_bytes())?;
            text.drain(..end);
        }
        Ok(())
    }
}

/// Keep up to three trailing bytes that could complete a character on the
/// next read. Other invalid sequences get a replacement character now.
fn complete_prefix(bytes: &[u8]) -> usize {
    if let Some(last) = bytes.utf8_chunks().last()
        && std::str::from_utf8(last.invalid()).is_err_and(|error| error.error_len().is_none())
    {
        return bytes.len() - last.invalid().len();
    }
    bytes.len()
}
