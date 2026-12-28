//! Sign-in, account deletion and the enforcement of sanctions on connections.
use super::{
    OnlineService,
    accounts::{AccountError, Accounts, Proven},
    sanctions::SanctionKind,
};
use crate::{
    gate::Now,
    protocol::{Blob, Credential, ErrorCode, ServerBody},
    token::{Scope, TokenRequest},
};
use engine_network::PeerId;
use std::{collections::BTreeSet, net::IpAddr};

fn account_error(error: AccountError) -> (ErrorCode, &'static str) {
    match error {
        AccountError::Disabled => (ErrorCode::Unsupported, "this sign-in method is not enabled"),
        AccountError::Refused => (ErrorCode::Unauthorized, "sign-in refused"),
        AccountError::Full => (ErrorCode::LimitExceeded, "no room for new identities"),
        AccountError::Internal => (ErrorCode::Internal, "internal error"),
    }
}

impl OnlineService {
    /// Enables guest and provider sign-in, account deletion and persistent sanctions. Without
    /// this call only token sign-in exists.
    #[must_use]
    pub fn with_accounts(mut self, accounts: Accounts) -> Self {
        self.accounts = Some(Box::new(accounts));
        self
    }
    /// The identity store, if sign-in is configured.
    pub fn accounts(&self) -> Option<&Accounts> {
        self.accounts.as_deref()
    }
    /// The identity store, for the operator.
    pub fn accounts_mut(&mut self) -> Option<&mut Accounts> {
        self.accounts.as_deref_mut()
    }
    /// Records the network address of `peer` for the per-address sign-in limit.
    pub fn set_peer_address(&mut self, peer: PeerId, address: IpAddr) {
        if self.addresses.len() < self.cfg.limits.max_peers {
            self.addresses.insert(peer, address);
        }
    }

    pub(super) fn connected_subjects(&self) -> BTreeSet<String> {
        self.by_subject.keys().cloned().collect()
    }

    fn prove(&self, credential: &Credential, now: Now) -> Result<Proven, AccountError> {
        let accounts = self.accounts.as_ref().ok_or(AccountError::Disabled)?;
        match credential {
            Credential::Guest { secret } => accounts.prove_guest(&secret.0),
            Credential::Provider { provider, token } => {
                accounts.prove_provider(provider, &token.0, now.unix_secs)
            }
        }
    }

    /// Rate limit and credential check shared by sign-in and deletion; refusals are answered.
    fn check_credential(
        &mut self,
        peer: PeerId,
        id: u32,
        credential: &Credential,
        now: Now,
    ) -> Option<Proven> {
        let address = self.addresses.get(&peer).copied();
        let Some(accounts) = self.accounts.as_mut() else {
            let (code, message) = account_error(AccountError::Disabled);
            self.refuse_sign_in(peer, id, code, message, now);
            return None;
        };
        if !accounts.allow_attempt(address, now.mono_ms) {
            self.stats.rate_limited = self.stats.rate_limited.saturating_add(1);
            self.refuse_sign_in(
                peer,
                id,
                ErrorCode::RateLimited,
                "too many sign-in attempts",
                now,
            );
            return None;
        }
        match self.prove(credential, now) {
            Ok(proven) => Some(proven),
            Err(error) => {
                self.stats.auth_failures = self.stats.auth_failures.saturating_add(1);
                let (code, message) = account_error(error);
                self.refuse_sign_in(peer, id, code, message, now);
                None
            }
        }
    }

    /// An unauthenticated peer is disconnected by a refusal; an authenticated one keeps its
    /// connection.
    fn refuse_sign_in(
        &mut self,
        peer: PeerId,
        id: u32,
        code: ErrorCode,
        message: &'static str,
        now: Now,
    ) {
        if self.peers.contains_key(&peer) {
            self.error(peer, id, code, message);
        } else {
            self.reject(peer, id, code, message, now);
        }
    }

    /// Answers with the reason and drops the peer if `subject` is banned.
    pub(super) fn refuse_banned(&mut self, peer: PeerId, id: u32, subject: &str, now: Now) -> bool {
        let Some(accounts) = self.accounts.as_mut() else {
            return false;
        };
        // A file that cannot be read keeps the sanctions already loaded.
        let _ = accounts.sanctions_mut().refresh();
        let Some(ban) = accounts
            .sanctions()
            .active(subject, SanctionKind::Ban, now.unix_secs)
        else {
            return false;
        };
        let message = match ban.until {
            Some(until) => format!("banned until {until}: {}", ban.reason),
            None => format!("banned: {}", ban.reason),
        };
        self.stats.auth_failures = self.stats.auth_failures.saturating_add(1);
        self.push_send(
            peer,
            id,
            ServerBody::Error {
                code: ErrorCode::Forbidden,
                message,
            },
        );
        self.drop_peer(peer, now);
        self.force_disconnect(peer, "banned");
        true
    }

    /// Whether `peer` is barred from matchmaking and lobbies; if so it is answered.
    pub(super) fn refuse_restricted(&mut self, peer: PeerId, id: u32, now: Now) -> bool {
        let Some(subject) = self.peers.get(&peer).map(|p| p.subject.clone()) else {
            return false;
        };
        let Some(accounts) = self.accounts.as_mut() else {
            return false;
        };
        let _ = accounts.sanctions_mut().refresh();
        let Some(restriction) =
            accounts
                .sanctions()
                .active(&subject, SanctionKind::Restrict, now.unix_secs)
        else {
            return false;
        };
        let message = format!("restricted: {}", restriction.reason);
        self.push_send(
            peer,
            id,
            ServerBody::Error {
                code: ErrorCode::Forbidden,
                message,
            },
        );
        true
    }

    pub(super) fn handle_sign_in(
        &mut self,
        peer: PeerId,
        id: u32,
        credential: &Credential,
        now: Now,
    ) {
        if self.peers.contains_key(&peer) {
            return self.error(peer, id, ErrorCode::Conflict, "already signed in");
        }
        let Some(proven) = self.check_credential(peer, id, credential, now) else {
            return;
        };
        if self.refuse_banned(peer, id, &proven.subject, now) {
            return;
        }
        let connected = self.connected_subjects();
        let Some(accounts) = self.accounts.as_mut() else {
            return;
        };
        if let Err(error) = accounts.admit(&proven, now.unix_secs, &connected) {
            let (code, message) = account_error(error);
            return self.reject(peer, id, code, message, now);
        }
        let lifetime_secs = accounts.policy().token_ttl_secs;
        let token = self.gate.fingerprint(peer).and_then(|cert_sha256| {
            self.issuer
                .issue(
                    &TokenRequest {
                        audience: &self.cfg.online_audience,
                        subject: &proven.subject,
                        session: None,
                        cert_sha256,
                        lifetime_secs,
                        scopes: vec![Scope::Connect],
                    },
                    now.unix_secs,
                )
                .ok()
        });
        let Some(token) = token else {
            return self.reject(
                peer,
                id,
                ErrorCode::Internal,
                "could not issue a token",
                now,
            );
        };
        self.push_send(
            peer,
            id,
            ServerBody::SignedIn {
                subject: proven.subject,
                token: Blob(token),
                expires_at: now.unix_secs.saturating_add(lifetime_secs),
            },
        );
    }

    /// Deletes the identity the credential proves, if it is the one named.
    pub(super) fn handle_delete_account(
        &mut self,
        peer: PeerId,
        id: u32,
        subject: &str,
        credential: &Credential,
        now: Now,
    ) {
        let Some(proven) = self.check_credential(peer, id, credential, now) else {
            return;
        };
        if proven.subject != subject {
            return self.refuse_sign_in(
                peer,
                id,
                ErrorCode::Forbidden,
                "only an identity's own credential deletes it",
                now,
            );
        }
        let Some(accounts) = self.accounts.as_mut() else {
            return;
        };
        if !accounts.contains(subject) {
            return self.refuse_sign_in(peer, id, ErrorCode::NotFound, "not found", now);
        }
        if let Err(error) = accounts.delete(subject) {
            let (code, message) = account_error(error);
            return self.refuse_sign_in(peer, id, code, message, now);
        }
        // The same credential will name the same subject. Its bounded join-code allowance
        // stays in force until the window expires, just as it does across a reconnect.
        self.directory.forget(subject);
        self.push_send(
            peer,
            id,
            ServerBody::AccountDeleted {
                subject: subject.to_owned(),
            },
        );
        if let Some(&other) = self.by_subject.get(subject) {
            self.drop_peer(other, now);
            self.force_disconnect(other, "account deleted");
        }
    }

    /// Applies sanctions set since the peers connected, and the store's periodic work.
    pub(super) fn tick_accounts(&mut self, now: Now) {
        if now.mono_ms < self.next_accounts_ms {
            return;
        }
        self.next_accounts_ms = now
            .mono_ms
            .saturating_add(self.cfg.limits.match_interval_ms);
        let connected = self.connected_subjects();
        let Some(accounts) = self.accounts.as_mut() else {
            return;
        };
        let _ = accounts.sanctions_mut().refresh();
        if !accounts.tick(now.mono_ms, now.unix_secs, &connected) {
            self.stats.store_failures = self.stats.store_failures.saturating_add(1);
        }
        let peers: Vec<(PeerId, String)> = self
            .peers
            .iter()
            .map(|(&peer, state)| (peer, state.subject.clone()))
            .collect();
        for (peer, subject) in peers {
            let sanctioned = |kind| {
                self.accounts.as_ref().is_some_and(|a| {
                    a.sanctions()
                        .active(&subject, kind, now.unix_secs)
                        .is_some()
                })
            };
            let banned = sanctioned(SanctionKind::Ban);
            let restricted = sanctioned(SanctionKind::Restrict);
            if banned {
                self.refuse_banned(peer, 0, &subject, now);
            } else if restricted && let Some(ticket) = self.matchmaker.peer_gone(peer) {
                self.push_send(
                    peer,
                    0,
                    ServerBody::TicketExpired {
                        ticket: ticket.id,
                        reason: "restricted".into(),
                    },
                );
            }
        }
    }
}
