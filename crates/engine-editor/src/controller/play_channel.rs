//! Messages to and from the running game. The play host carries them; a host without a channel
//! refuses. The messages are not recorded in the status or the log.
use super::EditorController;
use engine_core::Result;
use serde_json::Value;

/// A request number returned by the host and echoed in its reply.
/// The number zero identifies unsolicited events.
pub type PlayRequestId = u64;

/// The message kind, request number and JSON body delivered to the editor.
pub type PlayMessage = (String, PlayRequestId, Value);

impl EditorController {
    /// Whether the host has a channel to the running game.
    #[must_use]
    pub fn offers_play_channel(&self) -> bool {
        self.host.offers_play_channel()
    }

    /// Queues a request to the running game and returns its number; the reply has the same one.
    ///
    /// # Errors
    ///
    /// Returns the host's refusal, such as no running game or a full queue.
    pub fn send_play_message(&mut self, kind: &str, body: Value) -> Result<PlayRequestId> {
        self.host.send_play_message(kind, body)
    }

    /// Accepts the events of `kind` that the game sends on its own.
    ///
    /// # Errors
    ///
    /// Returns the host's refusal of the kind.
    pub fn listen_play_messages(&mut self, kind: &str) -> Result<()> {
        self.host.listen_play_messages(kind)
    }

    /// The next message of the game as kind, request number (0 for an event) and body, without
    /// waiting for one.
    ///
    /// # Errors
    ///
    /// Returns once that messages were lost because they were not received in time.
    pub fn receive_play_message(&mut self) -> Result<Option<PlayMessage>> {
        self.host.receive_play_message()
    }
}
