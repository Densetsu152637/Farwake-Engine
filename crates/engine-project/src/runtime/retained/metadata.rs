//! Keep the two ordered draw maps immutable while their visible inputs agree. Compare in
//! extraction order so unchanged draws need neither a tree lookup nor a temporary allocation.

use crate::rendering3d::{DrawId, MeshDrawOptions3D, MotionSnapshot, SceneRenderFrame, Shared};
use std::{collections::BTreeMap, ptr, sync::Arc};

struct DrawMap<T> {
    entries: Vec<(DrawId, T)>,
    used: usize,
    dirty: bool,
    published: Shared<BTreeMap<DrawId, T>>,
}

impl<T> Default for DrawMap<T> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            used: 0,
            dirty: false,
            published: Shared::default(),
        }
    }
}

impl<T: Clone> DrawMap<T> {
    fn record(&mut self, id: &DrawId, value: &T, same: impl Fn(&T, &T) -> bool) {
        let index = self.used;
        self.used += 1;
        if let Some((old_id, old_value)) = self.entries.get_mut(index) {
            if ptr::eq(old_id.as_str(), id.as_str()) && same(old_value, value) {
                return;
            }
            *old_id = id.clone();
            *old_value = value.clone();
        } else {
            self.entries.push((id.clone(), value.clone()));
        }
        self.dirty = true;
    }

    fn publish(&mut self) -> Shared<BTreeMap<DrawId, T>> {
        if self.dirty || self.used != self.entries.len() {
            self.entries.truncate(self.used);
            self.published = self
                .entries
                .iter()
                .cloned()
                .collect::<BTreeMap<_, _>>()
                .into();
            self.dirty = false;
        }
        self.published.clone()
    }
}

fn same_motion(old: &MotionSnapshot, new: &MotionSnapshot) -> bool {
    old.owner == new.owner
        && old.motion.revision == new.motion.revision
        && match (&old.motion.displaced, &new.motion.displaced) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
}

/// Only the last published maps and a reusable comparison buffer for each are retained.
#[derive(Default)]
pub(super) struct VisibleMetadata {
    options: DrawMap<Shared<MeshDrawOptions3D>>,
    motion: DrawMap<MotionSnapshot>,
}

impl VisibleMetadata {
    pub(super) fn begin(&mut self) {
        // Keep dirty flags across a failed extraction. Its partial changes to the comparison
        // buffers have not been published, even if the next extraction sees the same prefix.
        self.options.used = 0;
        self.motion.used = 0;
    }

    pub(super) fn record(
        &mut self,
        id: &DrawId,
        options: Option<&Shared<MeshDrawOptions3D>>,
        motion: Option<MotionSnapshot>,
    ) {
        if let Some(options) = options {
            self.options.record(id, options, |a, b| ptr::eq(&**a, &**b));
        }
        if let Some(snapshot) = motion {
            self.motion.record(id, &snapshot, same_motion);
        }
    }

    pub(super) fn publish(&mut self, frame: &mut SceneRenderFrame) {
        frame.mesh_options = self.options.publish();
        frame.mesh_motion = self.motion.publish();
    }
}
