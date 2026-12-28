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
    seen: Vec<u8>,
    entries: Vec<Sanction>,
}
impl SanctionStore {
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
            self.seen.clear();
            self.entries.clear();
            return Ok(());
        };
        if bytes != self.seen {
            let file: SanctionFile = storage::parse(&bytes)?;
            self.entries = file.sanctions;
            self.seen = bytes;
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
        self.entries.retain(|s| {
            s.active(now) && (s.subject != sanction.subject || s.kind != sanction.kind)
        });
        self.entries.push(sanction);
        self.save()
    }
    /// Removes the sanctions of `subject` (of one kind, or all) and saves. Returns how many.
    ///
    /// # Errors
    ///
    /// The I/O error.
    pub fn lift(&mut self, subject: &str, kind: Option<SanctionKind>) -> std::io::Result<usize> {
        self.refresh()?;
        let before = self.entries.len();
        self.entries
            .retain(|s| s.subject != subject || kind.is_some_and(|k| k != s.kind));
        let lifted = before - self.entries.len();
        if lifted > 0 {
            self.save()?;
        }
        Ok(lifted)
    }
    fn save(&mut self) -> std::io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let file = SanctionFile {
            sanctions: self.entries.clone(),
        };
        self.seen = storage::write(path, &file)?;
        Ok(())
    }
}
