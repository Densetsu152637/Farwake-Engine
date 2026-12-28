//! The GPU time of each frame for a CSV capture, when `ENGINE_FRAME_TIMING` is not
//! asked for. Off until a capture asks: every hook is then one flag check.
use super::{GpuRenderer, RenderStats};
use crate::{GpuContext, error::Result, present_timing::GpuTimer};
use engine_core::bevy_ecs::world::World;
use engine_project::rendering3d::SceneRenderFrame;
use std::sync::atomic::{AtomicBool, Ordering};

static WANTED: AtomicBool = AtomicBool::new(false);

/// Time the GPU work of every later frame of the process.
pub(crate) fn time_gpu_frames() {
    WANTED.store(true, Ordering::Relaxed);
}

/// The timestamps of one renderer.
#[derive(Default)]
pub(super) struct CaptureTimer {
    /// `None` until a frame is timed, and on a device without timestamp queries.
    timer: Option<GpuTimer>,
    /// A frame is being timed.
    open: bool,
}

impl CaptureTimer {
    /// Starts timing a frame; false when frames are not timed or one already is.
    fn begin(&mut self, gpu: &GpuContext) -> bool {
        if self.open || !WANTED.load(Ordering::Relaxed) {
            return false;
        }
        if self.timer.is_none() {
            self.timer = GpuTimer::new(gpu);
        }
        let Some(timer) = &mut self.timer else {
            return false;
        };
        // Publishes the times of the earlier frames that arrived since.
        timer.drain(|_, _| {});
        timer.begin(gpu, 0);
        self.open = true;
        true
    }

    fn end(&mut self, gpu: &GpuContext) {
        if let Some(timer) = &mut self.timer {
            timer.end(gpu);
        }
        self.open = false;
    }
}

impl GpuRenderer {
    /// Renders the frame between two timestamps; `None` when the caller is to render
    /// it as usual.
    pub(super) fn render_captured(
        &mut self,
        frame: &SceneRenderFrame,
        target: &wgpu::TextureView,
        world: Option<&World>,
    ) -> Option<Result<RenderStats>> {
        if !self.capture_timer.begin(&self.gpu) {
            return None;
        }
        let result = self.render_scene_without_generation(frame, target, world);
        self.capture_timer.end(&self.gpu);
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{OffscreenTarget, RenderLimits, WgpuOptions};
    use engine_core::EngineApp;
    use engine_project::{Camera2D, runtime::RenderFrame};

    #[test]
    #[ignore = "requires a real GPU adapter with timestamp queries"]
    fn a_rendered_frame_puts_its_gpu_time_in_the_csv_without_frame_timing() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("run.csv");
        let mut app = EngineApp::new();
        app.start_capture(Some(&path), None).unwrap();
        time_gpu_frames();
        let requirements = crate::GpuRequirements::default()
            .with(
                crate::DeviceFeatureRequest::new("capture test")
                    .require(crate::present_timing::gpu_timer_features()),
            )
            .unwrap();
        let gpu = GpuContext::headless_with_options(&WgpuOptions {
            requirements,
            ..Default::default()
        })
        .unwrap();
        let target = OffscreenTarget::new(&gpu, 64, 64).unwrap();
        let mut renderer = GpuRenderer::new(gpu, target.info, RenderLimits::default()).unwrap();
        let frame = RenderFrame {
            camera: Camera2D {
                logical_size: [64, 64],
                ..Default::default()
            },
            draws: vec![],
        };
        // Each render publishes the time of the one before. Several rows: a capture test
        // running beside this one may take one published time.
        for _ in 0..8 {
            renderer.render(&frame, &target.view, None).unwrap();
            renderer.gpu.wait_idle().unwrap();
            app.tick(0.1).unwrap();
        }
        app.shutdown().unwrap();

        let csv = std::fs::read_to_string(&path).unwrap();
        let timed = csv
            .lines()
            .skip(1)
            .filter_map(|row| row.split(',').nth(3)?.parse::<f64>().ok())
            .any(|milliseconds| milliseconds > 0.0);
        assert!(timed, "{csv}");
    }
}
