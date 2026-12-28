//! Fail configuration before either store can create a file at the other's destination.
use super::{IdentitySettings, OnlineError};
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

impl IdentitySettings {
    pub(super) fn validate(&self) -> Result<(), OnlineError> {
        let mut names = BTreeSet::new();
        if self
            .providers
            .iter()
            .any(|provider| !names.insert(&provider.name))
        {
            return Err(OnlineError::Config("duplicate provider name".into()));
        }
        match distinct(&self.identity_file, &self.sanctions_file) {
            Ok(true) => Ok(()),
            Ok(false) => Err(OnlineError::Config(
                "identity_file and sanctions_file must be distinct".into(),
            )),
            Err(_) => Err(OnlineError::Config(
                "cannot verify identity_file and sanctions_file destinations".into(),
            )),
        }
    }
}

fn destination(path: &Path) -> io::Result<PathBuf> {
    if path.try_exists()? {
        return fs::canonicalize(path);
    }
    // An unresolved link must not silently become a new store.
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
        Ok(_) => return Err(io::ErrorKind::InvalidInput.into()),
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let file = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    Ok(fs::canonicalize(parent)?.join(file))
}

fn distinct(identity: &Path, sanctions: &Path) -> io::Result<bool> {
    if identity.try_exists()? && sanctions.try_exists()? {
        return same_file::is_same_file(identity, sanctions).map(|same| !same);
    }
    let a = destination(identity)?;
    let b = destination(sanctions)?;
    #[cfg(windows)]
    if a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase() {
        return Ok(false);
    }
    Ok(a != b)
}
