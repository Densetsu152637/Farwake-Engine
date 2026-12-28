//! Sign-in identities: guests and provider accounts, their persistence, the per-address limit,
//! the cap with expiry of idle guests, and the sanctions that apply to them.
use super::{sanctions::SanctionStore, storage};
use crate::{limiter::FailureWindow, token::provider::Provider};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::{
    digest, hmac,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    net::IpAddr,
    path::PathBuf,
};

/// Length of a guest's device secret.
pub const DEVICE_SECRET_BYTES: usize = 32;
const MAX_TRACKED_ADDRESSES: usize = 4096;
const SAVE_INTERVAL_MS: u64 = 1_000;
const PRUNE_INTERVAL_SECS: u64 = 60;
const GUEST: &str = "guest";
// Reserve room for punctuation, both bounded identifiers, the hash, timestamps and flags
// before promising a durable identity. The serializer independently enforces the byte ceiling.
const MAX_FILE_IDENTITIES: usize = (storage::MAX_STORE_BYTES - 1024) / 384;

/// What sign-in allows. Everything is off by default.
#[derive(Debug)]
pub struct SignInPolicy {
    /// Whether guests may sign in with a device secret.
    pub anonymous: bool,
    /// The configured providers.
    pub providers: Vec<Provider>,
    /// Most identities stored.
    pub max_identities: usize,
    /// Idle guest retention. Before the first successful hello this is capped at the token lifetime.
    pub guest_idle_expiry_secs: u64,
    /// Sign-in and deletion attempts one address may make per window.
    pub attempts_per_address: u32,
    /// Length of that window.
    pub attempt_window_ms: u64,
    /// Lifetime of the engine token a sign-in returns.
    pub token_ttl_secs: u64,
}
impl Default for SignInPolicy {
    fn default() -> Self {
        Self {
            anonymous: false,
            providers: Vec::new(),
            max_identities: 100_000,
            guest_idle_expiry_secs: 90 * 24 * 3600,
            attempts_per_address: 10,
            attempt_window_ms: 60_000,
            token_ttl_secs: 3600,
        }
    }
}

/// Why a sign-in or deletion was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum AccountError {
    /// Guest sign-in or the named provider is not configured.
    Disabled,
    /// The credential was refused.
    Refused,
    /// The identity cap is reached.
    Full,
    /// The system failed.
    Internal,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    /// `guest` or the provider's name.
    origin: String,
    /// SHA-256 of the device secret or of the provider's subject. Never the value itself.
    credential_sha256: String,
    created: u64,
    last_seen: u64,
    /// Older files lack this marker. Preserve their guests as established identities.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    awaiting_hello: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct IdentityFile {
    /// Key of the subject derivation, so a subject says nothing about its credential.
    salt: String,
    identities: BTreeMap<String, Record>,
}

/// A credential that was checked: who it names.
pub struct Proven {
    /// The identity's subject.
    pub subject: String,
    origin: String,
    credential_sha256: String,
}

/// The identity store with its policy and sanctions.
pub struct Accounts {
    policy: SignInPolicy,
    sanctions: SanctionStore,
    path: Option<PathBuf>,
    file: IdentityFile,
    attempts: BTreeMap<IpAddr, FailureWindow>,
    dirty: bool,
    next_save_ms: u64,
    next_prune_unix: u64,
}
impl Accounts {
    /// Opens the store. Without `path` identities live as long as the process.
    ///
    /// # Errors
    ///
    /// `InvalidInput` for duplicate providers or overlapping stores. If either store is new,
    /// names differing only by case in the same directory count as overlapping. Other errors
    /// include I/O failures, `InvalidData` for invalid JSON and `Other` if randomness fails.
    pub fn open(
        policy: SignInPolicy,
        path: Option<PathBuf>,
        sanctions: SanctionStore,
    ) -> std::io::Result<Self> {
        let mut names = BTreeSet::new();
        if policy
            .providers
            .iter()
            .any(|provider| !names.insert(provider.name()))
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "duplicate provider name",
            ));
        }
        if let (Some(identity), Some(sanctions_path)) = (path.as_deref(), sanctions.file_path())
            && !storage::distinct_store_paths(identity, sanctions_path)?
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "identity and sanctions stores must be distinct",
            ));
        }
        let mut file = IdentityFile::default();
        if let Some(path) = &path
            && let Some(bytes) = storage::read(path)?
        {
            file = storage::parse(&bytes)?;
        }
        let mut accounts = Self {
            policy,
            sanctions,
            path,
            file,
            attempts: BTreeMap::new(),
            dirty: false,
            next_save_ms: 0,
            next_prune_unix: 0,
        };
        if accounts.file.salt.is_empty() {
            let mut salt = [0u8; 32];
            SystemRandom::new()
                .fill(&mut salt)
                .map_err(|_| std::io::Error::other("no randomness"))?;
            accounts.file.salt = URL_SAFE_NO_PAD.encode(salt);
            accounts.save()?;
        }
        Ok(accounts)
    }
    /// The sign-in policy.
    pub fn policy(&self) -> &SignInPolicy {
        &self.policy
    }
    pub(super) fn file_backed(&self) -> bool {
        self.path.is_some()
    }
    /// The sanctions in force.
    pub fn sanctions(&self) -> &SanctionStore {
        &self.sanctions
    }
    /// The sanctions, for the operator.
    pub fn sanctions_mut(&mut self) -> &mut SanctionStore {
        &mut self.sanctions
    }
    /// Stored identities.
    pub fn len(&self) -> usize {
        self.file.identities.len()
    }
    /// Whether no identity is stored.
    pub fn is_empty(&self) -> bool {
        self.file.identities.is_empty()
    }
    /// Whether `subject` is stored.
    pub fn contains(&self, subject: &str) -> bool {
        self.file.identities.contains_key(subject)
    }

    /// Counts one attempt from `address`; false when it is over its limit. Peers without a known
    /// address share one allowance. IPv6 is limited per /64.
    pub fn allow_attempt(&mut self, address: Option<IpAddr>, now_ms: u64) -> bool {
        let key = match address.map(|a| a.to_canonical()) {
            Some(IpAddr::V6(v6)) => {
                IpAddr::from((v6.to_bits() & !u128::from(u64::MAX)).to_be_bytes())
            }
            Some(v4) => v4,
            None => IpAddr::from([0, 0, 0, 0]),
        };
        if !self.attempts.contains_key(&key) && self.attempts.len() >= MAX_TRACKED_ADDRESSES {
            self.attempts.retain(|_, w| !w.is_stale(now_ms));
            if self.attempts.len() >= MAX_TRACKED_ADDRESSES {
                return false;
            }
        }
        let (max, window) = (
            self.policy.attempts_per_address,
            self.policy.attempt_window_ms,
        );
        let entry = self
            .attempts
            .entry(key)
            .or_insert_with(|| FailureWindow::starting_at(max, window, now_ms));
        if !entry.open(now_ms) {
            return false;
        }
        entry.record_failure(now_ms);
        true
    }

    fn proven(&self, origin: &str, secret: &[u8]) -> Proven {
        let hash = URL_SAFE_NO_PAD.encode(digest::digest(&digest::SHA256, secret));
        let key = hmac::Key::new(hmac::HMAC_SHA256, self.file.salt.as_bytes());
        let tag = hmac::sign(&key, format!("{origin}\0{hash}").as_bytes());
        let id: String = tag.as_ref()[..16]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        Proven {
            subject: format!("{origin}-{id}"),
            origin: origin.to_owned(),
            credential_sha256: hash,
        }
    }
    /// Checks a guest's device secret.
    ///
    /// # Errors
    ///
    /// [`AccountError::Disabled`] unless guests are enabled; [`AccountError::Refused`] for a
    /// secret of the wrong length.
    pub fn prove_guest(&self, secret: &[u8]) -> Result<Proven, AccountError> {
        if !self.policy.anonymous {
            return Err(AccountError::Disabled);
        }
        if secret.len() != DEVICE_SECRET_BYTES {
            return Err(AccountError::Refused);
        }
        Ok(self.proven(GUEST, secret))
    }
    /// Checks a provider's token.
    ///
    /// # Errors
    ///
    /// [`AccountError::Disabled`] for a provider that is not configured;
    /// [`AccountError::Refused`] if it does not verify.
    pub fn prove_provider(
        &self,
        provider: &str,
        token: &[u8],
        now_unix: u64,
    ) -> Result<Proven, AccountError> {
        let provider = self
            .policy
            .providers
            .iter()
            .find(|p| p.name() == provider)
            .ok_or(AccountError::Disabled)?;
        let subject = provider
            .verify(token, now_unix)
            .map_err(|_| AccountError::Refused)?;
        Ok(self.proven(provider.name(), subject.as_bytes()))
    }

    /// Records a sign-in of a proven identity, creating it if needed. `connected` identities are
    /// never expired.
    ///
    /// # Errors
    ///
    /// [`AccountError::Full`] at the cap once idle guests are removed.
    pub fn admit(
        &mut self,
        proven: &Proven,
        now_unix: u64,
        connected: &BTreeSet<String>,
    ) -> Result<(), AccountError> {
        if let Some(record) = self.file.identities.get_mut(&proven.subject) {
            record.last_seen = now_unix;
        } else {
            let capacity = if self.path.is_some() {
                self.policy.max_identities.min(MAX_FILE_IDENTITIES)
            } else {
                self.policy.max_identities
            };
            if self.file.identities.len() >= capacity {
                self.expire_idle_guests(now_unix, connected);
            }
            if self.file.identities.len() >= capacity {
                return Err(AccountError::Full);
            }
            self.file.identities.insert(
                proven.subject.clone(),
                Record {
                    origin: proven.origin.clone(),
                    credential_sha256: proven.credential_sha256.clone(),
                    created: now_unix,
                    last_seen: now_unix,
                    awaiting_hello: proven.origin == GUEST,
                },
            );
        }
        self.dirty = true;
        Ok(())
    }
    /// Marks a stored identity as seen on an authenticated connection.
    pub fn seen(&mut self, subject: &str, now_unix: u64) {
        if let Some(record) = self.file.identities.get_mut(subject) {
            record.awaiting_hello = false;
            record.last_seen = now_unix;
            self.dirty = true;
        }
    }
    /// Removes guests idle for longer than the policy allows. Sanctions are kept.
    pub fn expire_idle_guests(&mut self, now_unix: u64, connected: &BTreeSet<String>) {
        let idle_limit = self.policy.guest_idle_expiry_secs;
        let pending_limit = idle_limit.min(self.policy.token_ttl_secs);
        let before = self.file.identities.len();
        self.file.identities.retain(|subject, record| {
            let limit = if record.awaiting_hello {
                pending_limit
            } else {
                idle_limit
            };
            record.origin != GUEST
                || connected.contains(subject)
                || now_unix.saturating_sub(record.last_seen) < limit
        });
        self.dirty |= before != self.file.identities.len();
    }
    /// Removes a stored identity and saves at once. Its sanctions are kept, and because the
    /// subject derives from the credential they apply again if it signs in anew.
    ///
    /// # Errors
    ///
    /// [`AccountError::Internal`] if the file cannot be written. The identity remains available
    /// for another deletion attempt.
    pub fn delete(&mut self, subject: &str) -> Result<(), AccountError> {
        let removed = self.file.identities.remove_entry(subject);
        if self.save().is_err() {
            // Player data and connected peers change only after a successful save.
            if let Some((subject, record)) = removed {
                self.file.identities.insert(subject, record);
            }
            return Err(AccountError::Internal);
        }
        Ok(())
    }
    /// Periodic work: expiry and delayed writing. `false` when writing failed.
    pub fn tick(&mut self, now_ms: u64, now_unix: u64, connected: &BTreeSet<String>) -> bool {
        if now_unix >= self.next_prune_unix {
            self.next_prune_unix = now_unix.saturating_add(PRUNE_INTERVAL_SECS);
            self.expire_idle_guests(now_unix, connected);
        }
        if self.dirty && now_ms >= self.next_save_ms {
            self.next_save_ms = now_ms.saturating_add(SAVE_INTERVAL_MS);
            return self.save().is_ok();
        }
        true
    }
    /// Writes the identity file now.
    ///
    /// # Errors
    ///
    /// The I/O error.
    pub fn save(&mut self) -> std::io::Result<()> {
        if let Some(path) = &self.path {
            storage::write(path, &self.file)?;
        }
        self.dirty = false;
        Ok(())
    }
}
impl Drop for Accounts {
    fn drop(&mut self) {
        if self.dirty {
            // Best effort for deferred activity and expiry changes. A lost guest is recreated
            // with the same subject at its next sign-in.
            let _ = self.save();
        }
    }
}
