//! Lobby and direct text chat.
use super::SessionId;
use serde::{Deserialize, Serialize};

/// Where a chat message goes. The sender is never part of a request: the server sets it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "to", rename_all = "snake_case", deny_unknown_fields)]
pub enum ChatTarget {
    /// Every other member of a session the sender is in.
    Lobby {
        /// The session.
        session_id: SessionId,
    },
    /// One player who shares a session with the sender.
    Player {
        /// The recipient's player name.
        player: String,
    },
}
