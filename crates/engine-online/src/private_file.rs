//! Publish an owner-only file after a complete write. The temporary file is in the same directory.
use ring::rand::{SecureRandom, SystemRandom};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

pub(crate) enum Publish {
    Create,
    Replace,
}

struct Candidate(PathBuf);
impl Drop for Candidate {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub(crate) fn write(path: &Path, bytes: &[u8], mode: Publish) -> io::Result<()> {
    publish(path, mode, |file| file.write_all(bytes))
}

fn publish(
    path: &Path,
    mode: Publish,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let mut nonce = [0; 16];
    SystemRandom::new()
        .fill(&mut nonce)
        .map_err(|_| io::Error::other("no randomness"))?;
    let temporary = path.with_file_name(format!(".online-{:032x}.tmp", u128::from_be_bytes(nonce)));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(&temporary)?;
    let candidate = Candidate(temporary);
    // Drop the open handle before cleanup, including on a failed write or sync.
    let mut file = file;
    write(&mut file)?;
    file.sync_all()?;
    drop(file);
    match mode {
        // Link a fully written file without replacing a concurrent creator's secret.
        Publish::Create => fs::hard_link(&candidate.0, path)?,
        Publish::Replace => fs::rename(&candidate.0, path)?,
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::Dir;

    #[test]
    fn failed_publication_leaves_no_partial_secret_or_candidate() {
        let dir = Dir::new("publish");
        let path = dir.file("secret");
        let failed = publish(&path, Publish::Create, |file| {
            file.write_all(b"partial")?;
            Err(io::Error::from(io::ErrorKind::StorageFull))
        });
        assert_eq!(failed.unwrap_err().kind(), io::ErrorKind::StorageFull);
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 0);
        write(&path, b"complete", Publish::Create).unwrap();
        assert!(write(&path, b"unwanted", Publish::Create).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"complete");
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }
}
