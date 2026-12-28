//! Perception updates, hearing hooks and event positions use local coordinates.
//! Navigation and queries can read the previous update before the next tick.
use super::Perceptions;
use crate::runtime::WorldOrigin;

impl Perceptions {
    /// Convert from the records' own frame, even just after a rebase.
    pub(in crate::ai) fn absolute(&self, position: [f32; 3]) -> [f32; 3] {
        self.memory_origin.absolute(position).map(|x| x as f32)
    }

    pub(super) fn align_origin(&mut self, origin: WorldOrigin) {
        let previous = self.memory_origin;
        if previous == origin {
            return;
        }
        self.memory.rebase_positions(previous.offset, origin.offset);
        for noise in &mut self.pending_noises {
            noise.position = origin.local(previous.absolute(noise.position));
        }
        self.memory_origin = origin;
    }
}
