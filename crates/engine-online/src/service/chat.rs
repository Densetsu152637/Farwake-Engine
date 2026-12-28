//! Lobby and direct text chat. Off unless `OnlineLimits::chat_enabled`; nothing is stored.
use super::OnlineService;
use crate::{
    gate::Now,
    protocol::{ChatTarget, ErrorCode, ServerBody},
};
use engine_network::PeerId;

impl OnlineService {
    pub(super) fn handle_chat(
        &mut self,
        peer: PeerId,
        id: u32,
        target: ChatTarget,
        text: String,
        now: Now,
    ) {
        if !self.cfg.limits.chat_enabled {
            return self.error(peer, id, ErrorCode::Unsupported, "chat is not enabled");
        }
        let Some(state) = self.peers.get_mut(&peer) else {
            return;
        };
        if !state.chat_bucket.allow(now.mono_ms) {
            self.stats.rate_limited = self.stats.rate_limited.saturating_add(1);
            return self.error(peer, id, ErrorCode::RateLimited, "slow down");
        }
        let from = state.subject.clone();
        if text.len() > self.cfg.limits.max_chat_bytes {
            return self.error(peer, id, ErrorCode::TooLarge, "chat text too long");
        }
        if !crate::text::valid_text(&text, self.cfg.limits.max_chat_bytes) {
            return self.error(peer, id, ErrorCode::BadRequest, "chat text");
        }
        let recipients: Vec<PeerId> = match &target {
            ChatTarget::Lobby { session_id } => {
                if !self.lobby.is_member(peer, *session_id) {
                    return self.error(peer, id, ErrorCode::NotFound, "not found");
                }
                self.lobby
                    .members(*session_id)
                    .into_iter()
                    .map(|(member, _)| member)
                    .filter(|&member| member != peer)
                    .collect()
            }
            ChatTarget::Player { player } => {
                let other = self.by_subject.get(player).copied();
                match other.filter(|&o| o != peer && self.lobby.share_session(peer, o)) {
                    Some(other) => vec![other],
                    // Strangers and absent players look the same: no presence oracle.
                    None => return self.error(peer, id, ErrorCode::NotFound, "not found"),
                }
            }
        };
        for recipient in recipients {
            if self
                .peers
                .get(&recipient)
                .is_some_and(|r| !r.muted.contains(&from))
            {
                self.push_send(
                    recipient,
                    0,
                    ServerBody::Chat {
                        from: from.clone(),
                        target: target.clone(),
                        text: text.clone(),
                    },
                );
            }
        }
        self.push_send(peer, id, ServerBody::Ack {});
    }

    pub(super) fn handle_set_muted(&mut self, peer: PeerId, id: u32, player: String, muted: bool) {
        let max = self.cfg.limits.max_muted_per_peer;
        let Some(state) = self.peers.get_mut(&peer) else {
            return;
        };
        if !muted {
            state.muted.remove(&player);
        } else if state.muted.len() < max || state.muted.contains(&player) {
            state.muted.insert(player);
        } else {
            return self.error(peer, id, ErrorCode::LimitExceeded, "too many muted players");
        }
        self.push_send(peer, id, ServerBody::Ack {});
    }
}
