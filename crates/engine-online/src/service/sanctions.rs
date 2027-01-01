//! Persistent bans and restrictions.
//!
//! The sanctions file is written only by the operator (the admin commands of
//! `engine-online-server`, through this module) and only read by the running server, so no client
//! request can reach a sanction operation and the two processes never overwrite each other.
use super::storage;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Longest sanction reason.
pub const MAX_REASON_BYTES: usize = 256;

/// What a sanction forbids.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SanctionKind {
    /// No sign-in and no authentication.
    Ban,
    /// Sign-in works; matchmaking and creating or joining lobbies do not.
    Restrict,
}

/// One sanction of one identity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sanction {
    /// The sanctioned identity.
    pub subject: String,
    /// What is forbidden.
    pub kind: SanctionKind,
    /// Shown to the sanctioned player.
    pub reason: String,
    /// Unix seconds of creation.
    pub created: u64,
    /// Unix seconds at which it ends; `None` lasts until it is lifted.
    pub until: Option<u64>,
}
impl Sanction {
    /// Whether it applies at `now_unix`.
    pub fn active(&self, now_unix: u64) -> bool {
        self.until.is_none_or(|until| until > now_unix)
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SanctionFile {
    sanctions: Vec<Sanction>,
}

/// The sanctions, in memory or backed by a file.
#[derive(Default)]
pub struct SanctionStore {
    path: Option<PathBuf>,
    seen: Option<Vec<u8>>,
    entries: Vec<Sanction>,
    #[cfg(test)]
    write_limit: Option<usize>,
}
impl SanctionStore {
    pub(super) fn file_path(&self) -> Option<&std::path::Path> {
        self.path.as_deref()
    }

    /// A store kept in memory only.
    #[must_use]
    pub fn in_memory() -> Self {
        Self::default()
    }
    /// The store backed by the file at `path`; a missing file is an empty store.
    ///
    /// # Errors
    ///
    /// The I/O error, or `InvalidData` for a file that is not a sanctions file.
    pub fn open(path: impl Into<PathBuf>) -> std::io::Result<Self> {
        let mut store = Self {
            path: Some(path.into()),
            ..Self::default()
        };
        store.refresh()?;
        Ok(store)
    }
    /// Takes over changes another process made to the file. On an error the sanctions already
    /// loaded stay in force.
    ///
    /// # Errors
    ///
    /// As [`open`](Self::open).
    pub fn refresh(&mut self) -> std::io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let Some(bytes) = storage::read(path)? else {
            self.seen = None;
            self.entries.clear();
            return Ok(());
        };
        if self.seen.as_ref() != Some(&bytes) {
            let file: SanctionFile = storage::parse(&bytes)?;
            self.entries = file.sanctions;
            self.seen = Some(bytes);
        }
        Ok(())
    }
    /// The sanction of `kind` that applies to `subject` at `now_unix`.
    pub fn active(&self, subject: &str, kind: SanctionKind, now_unix: u64) -> Option<&Sanction> {
        self.entries
            .iter()
            .find(|s| s.kind == kind && s.subject == subject && s.active(now_unix))
    }
    /// Every sanction that applies at `now_unix`.
    pub fn list(&self, now_unix: u64) -> impl Iterator<Item = &Sanction> {
        self.entries.iter().filter(move |s| s.active(now_unix))
    }
    /// Sets the sanction of `sanction.kind` of its subject, replacing an earlier one, and saves.
    ///
    /// # Errors
    ///
    /// `InvalidInput` for an unusable subject or reason, otherwise the I/O error.
    pub fn set(&mut self, sanction: Sanction) -> std::io::Result<()> {
        if !crate::text::valid_text(&sanction.subject, crate::token::MAX_NAME_BYTES)
            || !crate::text::valid_text(&sanction.reason, MAX_REASON_BYTES)
        {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        self.refresh()?;
        let now = sanction.created;
        let mut entries = self.entries.clone();
        entries.retain(|s| {
            s.active(now) && (s.subject != sanction.subject || s.kind != sanction.kind)
        });
        entries.push(sanction);
        self.commit(entries)
    }
    /// Removes the sanctions of `subject` (of one kind, or all) and saves. Returns how many.
    ///
    /// # Errors
    ///
    /// The I/O error.
    pub fn lift(&mut self, subject: &str, kind: Option<SanctionKind>) -> std::io::Result<usize> {
        self.refresh()?;
        let mut entries = self.entries.clone();
        entries.retain(|s| s.subject != subject || kind.is_some_and(|k| k != s.kind));
        let lifted = self.entries.len() - entries.len();
        if lifted > 0 {
            self.commit(entries)?;
        }
        Ok(lifted)
    }
    fn commit(&mut self, entries: Vec<Sanction>) -> std::io::Result<()> {
        let file = SanctionFile { sanctions: entries };
        if let Some(path) = &self.path {
            let limit = storage::MAX_STORE_BYTES;
            #[cfg(test)]
            let limit = self.write_limit.unwrap_or(limit);
            self.seen = Some(storage::write_bounded(path, &file, limit)?);
        }
        self.entries = file.sanctions;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::Dir;

    #[test]
    fn failed_lift_and_set_never_change_live_or_persisted_sanctions() {
        let dir = Dir::new("failed-sanctions");
        let path = dir.file("sanctions");
        let mut store = SanctionStore::open(&path).unwrap();
        let ban = |subject: &str| Sanction {
            subject: subject.into(),
            kind: SanctionKind::Ban,
            reason: "test".into(),
            created: 100,
            until: None,
        };
        store.set(ban("a")).unwrap();
        store.write_limit = Some(1);
        assert_eq!(
            store.lift("a", None).unwrap_err().kind(),
            std::io::ErrorKind::FileTooLarge
        );
        assert!(store.active("a", SanctionKind::Ban, 101).is_some());
        assert_eq!(
            store.set(ban("b")).unwrap_err().kind(),
            std::io::ErrorKind::FileTooLarge
        );
        store.refresh().unwrap();
        assert!(store.active("b", SanctionKind::Ban, 101).is_none());
        store.write_limit = None;
        store.set(ban("c")).unwrap();
        let restarted = SanctionStore::open(&path).unwrap();
        let subjects: Vec<_> = restarted.list(101).map(|s| s.subject.as_str()).collect();
        assert_eq!(subjects, ["a", "c"]);
    }
}
