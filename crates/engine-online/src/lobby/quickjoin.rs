//! Quick join: list public sessions with a free slot and join the first that still has one.
//!
//! Sans-IO: send [`QuickJoin::start`], then feed every answer to [`QuickJoin::on_response`]. A
//! session that filled up (or vanished) between the list and the join is skipped, as is one
//! whose host removed this player. Private
//! sessions are never listed and cannot be joined by id, so quick join cannot choose one.
use crate::limits::OnlineLimits;
use crate::protocol::{
    Blob, ClientBody, ErrorCode, JoinTarget, ServerBody, SessionFilter, SessionId, SessionView,
};
use std::collections::VecDeque;

/// The message of the `Forbidden` answer to a player the host removed from a session.
pub(crate) const REMOVED_MESSAGE: &str = "removed from this session";

/// Times the list is read again after every listed session refused.
const ROUNDS: u32 = 3;
const PAGE: u16 = 25;

/// What to do next.
#[derive(Debug, PartialEq)]
pub enum QuickJoinStep {
    /// Send this request and feed its answer back.
    Send(ClientBody),
    /// Joined.
    Joined {
        /// The session.
        session: SessionView,
        /// Join token for the game server.
        join_token: Blob,
    },
    /// No public session would take the player; creating one is the usual next step.
    NoMatch,
    /// The server refused for another reason.
    Failed {
        /// Machine-readable reason.
        code: ErrorCode,
        /// Human-readable reason.
        message: String,
    },
}

/// The state of one quick join.
pub struct QuickJoin {
    filter: SessionFilter,
    page: u16,
    queue: VecDeque<SessionId>,
    next_page: Option<SessionId>,
    rounds: u32,
    /// Whether the last request sent was a join.
    joining: bool,
}
impl QuickJoin {
    /// Looks for sessions with space using the default limits.
    #[must_use]
    pub fn new(filter: SessionFilter) -> Self {
        Self::with_limits(filter, &OnlineLimits::default())
    }
    /// Uses the server's configured page cap for every list request and retry.
    #[must_use]
    pub fn with_limits(mut filter: SessionFilter, limits: &OnlineLimits) -> Self {
        filter.has_space = true;
        Self {
            filter,
            page: limits.max_list_page.clamp(1, usize::from(PAGE)) as u16,
            queue: VecDeque::new(),
            next_page: None,
            rounds: ROUNDS,
            joining: false,
        }
    }
    /// The first request.
    pub fn start(&self) -> ClientBody {
        self.list(None)
    }
    fn list(&self, after: Option<SessionId>) -> ClientBody {
        ClientBody::ListSessions {
            filter: self.filter.clone(),
            after,
            limit: self.page,
        }
    }
    fn advance(&mut self) -> QuickJoinStep {
        self.joining = false;
        if let Some(session_id) = self.queue.pop_front() {
            self.joining = true;
            return QuickJoinStep::Send(ClientBody::JoinSession {
                target: JoinTarget::Id { session_id },
                candidates: None,
            });
        }
        if let Some(after) = self.next_page.take() {
            return QuickJoinStep::Send(self.list(Some(after)));
        }
        self.rounds = self.rounds.saturating_sub(1);
        if self.rounds == 0 {
            QuickJoinStep::NoMatch
        } else {
            QuickJoinStep::Send(self.list(None))
        }
    }
    /// Takes the answer to the last request.
    pub fn on_response(&mut self, body: ServerBody) -> QuickJoinStep {
        match body {
            ServerBody::SessionList { sessions, next } => {
                if sessions.is_empty() && next.is_none() {
                    return QuickJoinStep::NoMatch;
                }
                self.queue = sessions.into_iter().map(|s| s.id).collect();
                self.next_page = next;
                self.advance()
            }
            ServerBody::Joined {
                session,
                join_token,
            } => QuickJoinStep::Joined {
                session,
                join_token,
            },
            ServerBody::Error {
                code: ErrorCode::Full | ErrorCode::NotFound,
                ..
            } => self.advance(),
            ServerBody::Error {
                code: ErrorCode::Forbidden,
                ref message,
            } if self.joining && message == REMOVED_MESSAGE => self.advance(),
            ServerBody::Error { code, message } => QuickJoinStep::Failed { code, message },
            _ => QuickJoinStep::Failed {
                code: ErrorCode::Internal,
                message: "unexpected answer".into(),
            },
        }
    }
}
