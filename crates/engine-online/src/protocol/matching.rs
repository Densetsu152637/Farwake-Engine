//! Matchmaking tickets.
use super::{Attributes, Blob};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A matchmaking request.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TicketSpec {
    /// Mode to be matched in.
    pub mode: String,
    /// Home region.
    pub region: String,
    /// Skill rating. Servers with a [`crate::PlayerDirectory`] rating override this claim.
    pub rating: i32,
    /// Local players this connection represents (split-screen guests count toward team size).
    #[serde(default = "one")]
    pub party_size: u8,
    /// Values compared for the mode's `must_match` keys.
    #[serde(default)]
    pub attributes: Attributes,
    /// Measured latency to regions, in milliseconds.
    #[serde(default)]
    pub latencies: BTreeMap<String, u16>,
    /// Connectivity candidates, if any.
    #[serde(default)]
    pub candidates: Option<Blob>,
}
fn one() -> u8 {
    1
}
