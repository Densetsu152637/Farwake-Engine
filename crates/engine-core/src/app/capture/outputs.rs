//! Hold every output open from identity comparison through truncation.
use super::{Capture, Error, ErrorKind, File, Path, PathBuf, Result};
use same_file::Handle;
use std::io;

type Output = (PathBuf, File);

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

pub(super) fn open(paths: [Option<&Path>; 3]) -> Result<[Option<Output>; 3]> {
    let [csv, trace, host] = paths;
    let outputs = [
        csv.map(create).transpose()?,
        trace.map(create).transpose()?,
        host.map(create).transpose()?,
    ];
    validate(
        outputs
            .iter()
            .flatten()
            .map(|(path, file)| (path.as_path(), file)),
    )?;
    for (path, file) in outputs.iter().flatten() {
        file.set_len(0).map_err(|e| invalid(path, e))?;
    }
    Ok(outputs)
}

pub(super) fn host_only(path: Option<&Path>, capture: Option<&Capture>) -> Result<Option<File>> {
    let Some(path) = path else {
        return Ok(None);
    };
    let (_, file) = create(path)?;
    let csv = capture
        .and_then(|c| c.csv.as_ref())
        .map(|csv| (csv.path.as_path(), csv.writer.get_ref()));
    let trace = capture
        .and_then(|c| c.trace.as_ref())
        .map(|(path, file)| (path.as_path(), file));
    validate([csv, trace, Some((path, &file))].into_iter().flatten())?;
    file.set_len(0).map_err(|e| invalid(path, e))?;
    Ok(Some(file))
}
