//! Hold every output open from identity comparison through truncation.
use super::{Capture, Error, ErrorKind, File, Path, PathBuf, Result};
use same_file::Handle;
use std::{
    io::{self, Write},
    sync::{Arc, Weak},
};

pub(super) type Output = (PathBuf, File);

/// An open host report returned by [`crate::EngineApp::start_capture_with_host_output`].
/// While this writer is alive, that app rejects capture paths identifying its
/// file. Flush the writer before dropping it to surface any pending I/O error.
#[derive(Debug)]
pub struct HostOutput {
    inner: Arc<Output>,
}

impl Write for HostOutput {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        (&self.inner.1).write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        (&self.inner.1).flush()
    }
}

/// The app can check the open handles without keeping a finished report open.
#[derive(Default)]
pub(in crate::app) struct HostOutputs(Vec<Weak<Output>>);

impl HostOutputs {
    pub(super) fn register(&mut self, output: Output) -> HostOutput {
        let inner = Arc::new(output);
        self.0.push(Arc::downgrade(&inner));
        HostOutput { inner }
    }

    pub(super) fn live(&mut self) -> Vec<Arc<Output>> {
        self.0.retain(|output| output.strong_count() != 0);
        self.0.iter().filter_map(Weak::upgrade).collect()
    }
}

fn borrowed((path, file): &Output) -> (&Path, &File) {
    (path.as_path(), file)
}

fn invalid(path: &Path, error: io::Error) -> Error {
    Error::new(
        ErrorKind::InvalidInput,
        format!("opening the capture file {}: {error}", path.display()),
    )
}

fn create(path: &Path) -> Result<Output> {
    let file = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|e| invalid(path, e))?;
    if !file.metadata().map_err(|e| invalid(path, e))?.is_file() {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            format!(
                "capture destination {} must be a regular file",
                path.display()
            ),
        ));
    }
    Ok((path.to_owned(), file))
}

fn validate<'a>(files: impl IntoIterator<Item = (&'a Path, &'a File)>) -> Result<()> {
    let mut identities: Vec<(&Path, Handle)> = Vec::new();
    for (path, file) in files {
        let identity = file
            .try_clone()
            .and_then(Handle::from_file)
            .map_err(|e| invalid(path, e))?;
        if let Some((other, _)) = identities.iter().find(|(_, seen)| *seen == identity) {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                format!(
                    "capture destinations {} and {} identify the same file",
                    other.display(),
                    path.display()
                ),
            ));
        }
        identities.push((path, identity));
    }
    Ok(())
}

impl HostOutputs {
    pub(super) fn open(&mut self, paths: [Option<&Path>; 3]) -> Result<[Option<Output>; 3]> {
        let [csv, trace, host] = paths;
        let outputs = [
            csv.map(create).transpose()?,
            trace.map(create).transpose()?,
            host.map(create).transpose()?,
        ];
        let live = self.live();
        validate(
            live.iter()
                .map(|output| borrowed(output))
                .chain(outputs.iter().flatten().map(borrowed)),
        )?;
        Ok(outputs)
    }

    pub(super) fn host_only(
        &mut self,
        path: Option<&Path>,
        capture: Option<&Capture>,
    ) -> Result<Option<HostOutput>> {
        let Some(path) = path else {
            return Ok(None);
        };
        let output = create(path)?;
        let csv = capture
            .and_then(|c| c.csv.as_ref())
            .map(|csv| (csv.path.as_path(), csv.writer.get_ref()));
        let trace = capture
            .and_then(|c| c.trace.as_ref())
            .map(|(path, file)| (path.as_path(), file));
        let live = self.live();
        let candidates = [csv, trace, Some(borrowed(&output))];
        validate(
            live.iter()
                .map(|output| borrowed(output))
                .chain(candidates.into_iter().flatten()),
        )?;
        output.1.set_len(0).map_err(|e| invalid(path, e))?;
        Ok(Some(self.register(output)))
    }
}

/// Keep an existing report intact if project loading fails before attachment.
pub(super) fn truncate(outputs: &[Option<Output>; 3]) -> Result<()> {
    for (path, file) in outputs.iter().flatten() {
        file.set_len(0).map_err(|e| invalid(path, e))?;
    }
    Ok(())
}
