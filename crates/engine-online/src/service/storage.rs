//! Small JSON files replaced atomically.
use serde::{Serialize, de::DeserializeOwned};
use std::{
    io::{self, Write},
    path::Path,
};

/// Largest file read back.
const MAX_STORE_BYTES: u64 = 64 * 1024 * 1024;

/// The file's bytes, or `None` if it does not exist.
pub(super) fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match std::fs::metadata(path) {
        Ok(meta) if meta.len() > MAX_STORE_BYTES => Err(io::ErrorKind::InvalidData.into()),
        Ok(_) => std::fs::read(path).map(Some),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}
pub(super) fn parse<T: DeserializeOwned>(bytes: &[u8]) -> io::Result<T> {
    serde_json::from_slice(bytes).map_err(|_| io::ErrorKind::InvalidData.into())
}
/// Writes `value` beside the file (mode 0600 on Unix) and renames it over. Returns the bytes.
pub(super) fn write<T: Serialize>(path: &Path, value: &T) -> io::Result<Vec<u8>> {
    let bytes =
        serde_json::to_vec(value).map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(format!(".{}.tmp", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&temporary, path)?;
    Ok(bytes)
}
