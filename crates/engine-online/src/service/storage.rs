//! Small JSON files replaced atomically.
use crate::private_file::{self, Publish};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    io::{self, Read, Write},
    path::Path,
};

/// Largest file read back.
pub(super) const MAX_STORE_BYTES: usize = 64 * 1024 * 1024;

/// The file's bytes, or `None` if it does not exist.
pub(super) fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match std::fs::File::open(path) {
        Ok(file) => {
            let meta = file.metadata()?;
            if !meta.is_file() || meta.len() > MAX_STORE_BYTES as u64 {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let mut bytes = Vec::with_capacity(meta.len() as usize);
            file.take(MAX_STORE_BYTES as u64 + 1)
                .read_to_end(&mut bytes)?;
            if bytes.len() > MAX_STORE_BYTES {
                return Err(io::ErrorKind::InvalidData.into());
            }
            Ok(Some(bytes))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}
pub(super) fn parse<T: DeserializeOwned>(bytes: &[u8]) -> io::Result<T> {
    serde_json::from_slice(bytes).map_err(|_| io::ErrorKind::InvalidData.into())
}
/// Writes `value` beside the file (mode 0600 on Unix) and renames it over. Returns the bytes.
pub(super) fn write<T: Serialize>(path: &Path, value: &T) -> io::Result<Vec<u8>> {
    write_bounded(path, value, MAX_STORE_BYTES)
}

struct Snapshot {
    bytes: Vec<u8>,
    limit: usize,
}
impl Write for Snapshot {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > self.limit - self.bytes.len() {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) fn write_bounded<T: Serialize>(
    path: &Path,
    value: &T,
    limit: usize,
) -> io::Result<Vec<u8>> {
    let mut snapshot = Snapshot {
        bytes: Vec::new(),
        limit: limit.min(MAX_STORE_BYTES),
    };
    serde_json::to_writer(&mut snapshot, value).map_err(|error| {
        io::Error::from(error.io_error_kind().unwrap_or(io::ErrorKind::InvalidData))
    })?;
    private_file::write(path, &snapshot.bytes, Publish::Replace)?;
    Ok(snapshot.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::Dir;

    #[test]
    fn snapshot_limit_includes_json_escaping_and_preserves_the_previous_store() {
        let dir = Dir::new("snapshot");
        let path = dir.file("db");
        write_bounded(&path, &"ab", 4).unwrap();
        let error = write_bounded(&path, &"a\n", 4).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::FileTooLarge);
        assert_eq!(read(&path).unwrap().unwrap(), br#""ab""#);
    }
}
