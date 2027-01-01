//! GPU readbacks can arrive after a later submission or a capture replacement.
use super::{CSV, Markers};

#[derive(Default)]
pub(super) struct Samples {
    submitted: u64,
    completed: u64,
    pending_ns: Option<u64>,
}

/// Identifies an asynchronous GPU measurement by app, capture and submission.
/// Dropping an uncompleted measurement leaves the next CSV sample unchanged.
#[must_use]
pub struct GpuFrame {
    markers: Markers,
    generation: u64,
    submission: u64,
}

impl GpuFrame {
    /// Supplies this frame's elapsed time to the next CSV row. An older
    /// submission cannot overwrite a newer result, even after it was read.
    pub fn finish(self, nanoseconds: u64) {
        let mut data = self.markers.data();
        if self.markers.capturing_gpu_time()
            && data.generation == self.generation
            && self.submission > data.gpu.completed
        {
            data.gpu.completed = self.submission;
            data.gpu.pending_ns = Some(nanoseconds);
        }
    }
}

impl Markers {
    /// Whether the current capture includes a CSV GPU time column.
    #[must_use]
    pub fn capturing_gpu_time(&self) -> bool {
        self.mode() & CSV != 0
    }

    /// Call when submitting a measured frame. Returns no token without an
    /// active CSV capture. Feed the readback to [`GpuFrame::finish`].
    pub fn begin_gpu_frame(&self) -> Option<GpuFrame> {
        if !self.capturing_gpu_time() {
            return None;
        }
        let mut data = self.data();
        if !self.capturing_gpu_time() {
            return None;
        }
        data.gpu.submitted = data.gpu.submitted.checked_add(1)?;
        Some(GpuFrame {
            markers: self.clone(),
            generation: data.generation,
            submission: data.gpu.submitted,
        })
    }

    /// Immediately supplies a synchronous GPU time to the next captured row.
    /// For asynchronous measurements use [`Self::begin_gpu_frame`].
    pub fn gpu_frame_time(&self, nanoseconds: u64) {
        if let Some(frame) = self.begin_gpu_frame() {
            frame.finish(nanoseconds);
        }
    }

    pub(crate) fn take_gpu_time(&self) -> Option<u64> {
        self.data().gpu.pending_ns.take()
    }
}
