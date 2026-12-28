//! Sessions: creation, listing, joining and the views of members and sessions.
use super::{Attributes, Blob, SessionId};
use serde::{Deserialize, Serialize};

/// Who runs a session's authority.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hosting {
    /// A member hosts and the host migrates when it leaves.
    Player,
    /// A dedicated server runs the game; the session has no player host.
    Dedicated,
}

/// Parameters of a new session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateSession {
    /// Display name.
    pub name: String,
    /// Game mode.
    pub mode: String,
    /// Most members.
    pub capacity: u16,
    /// Unlisted and joinable by code only.
    #[serde(default)]
    pub private: bool,
    /// Initial session attributes.
    #[serde(default)]
    pub attributes: Attributes,
    /// The creator's connectivity candidates (opaque; consumed by the NAT traversal layer).
    #[serde(default)]
    pub candidates: Option<Blob>,
}

/// Constraints of a session list.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionFilter {
    /// Only this mode.
    #[serde(default)]
    pub mode: Option<String>,
    /// Exact-match attribute constraints.
    #[serde(default)]
    pub attributes: Attributes,
    /// Only sessions with a free slot.
    #[serde(default)]
    pub has_space: bool,
    /// Only names starting with this.
    #[serde(default)]
    pub name_prefix: Option<String>,
}

/// How a join names its session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "snake_case", deny_unknown_fields)]
pub enum JoinTarget {
    /// Public sessions only.
    Id {
        /// The session to join.
        session_id: SessionId,
    },
    /// Private join code.
    Code {
        /// The code the host shared.
        code: String,
    },
}

/// A member as others see it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemberView {
    /// Player name.
    pub player: String,
    /// Ready flag.
    pub ready: bool,
    /// Whether it is the host.
    pub host: bool,
    /// Team, in a matched session.
    pub team: Option<u8>,
    /// Connectivity candidates, if any.
    pub candidates: Option<Blob>,
}

/// A session as its members see it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionView {
    /// Session identifier.
    pub id: SessionId,
    /// Display name.
    pub name: String,
    /// Game mode.
    pub mode: String,
    /// Most members.
    pub capacity: u16,
    /// Unlisted and joinable by code only.
    pub private: bool,
    /// Who runs the game.
    pub hosting: Hosting,
    /// Host epoch; increments on every host change.
    pub epoch: u64,
    /// Player name of the host, if a member hosts.
    pub host: Option<String>,
    /// SHA-256 of the certificate the current host's game server presents, once the host
    /// registered it (`SetGameIdentity`). Joiners pin this value.
    #[serde(default)]
    pub host_fingerprint: Option<Blob>,
    /// Session attributes.
    pub attributes: Attributes,
    /// Current members.
    pub members: Vec<MemberView>,
    /// Private join code, shown only to the current host.
    pub code: Option<String>,
}

/// A public session in a list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionSummary {
    /// Session identifier.
    pub id: SessionId,
    /// Display name.
    pub name: String,
    /// Game mode.
    pub mode: String,
    /// Most members.
    pub capacity: u16,
    /// Current member count.
    pub members: u16,
    /// Who runs the game.
    pub hosting: Hosting,
    /// Player name of the host, if a member hosts.
    pub host: Option<String>,
    /// Session attributes.
    pub attributes: Attributes,
}
