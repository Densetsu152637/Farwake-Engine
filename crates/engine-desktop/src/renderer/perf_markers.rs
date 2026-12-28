//! Each renderer routes a captured frame to exactly one GPU timer.
use super::{GpuRenderer, RenderStats};
use crate::{GpuContext, error::Result, present_timing::GpuTimer};
use engine_core::{GpuFrame, Markers, bevy_ecs::world::World};
use engine_project::rendering3d::SceneRenderFrame;

#[derive(Default)]
pub(crate) enum CaptureSource {
    #[default]
    Off,
    Renderer(Markers),
    Presentation(Markers),
}

impl CaptureSource {
    /// A window's existing frame timer can supply both reports.
    pub(crate) fn new(markers: Markers, frame_timing: bool) -> Self {
        if !markers.capturing_gpu_time() {
            Self::Off
        } else if frame_timing {
            Self::Presentation(markers)
        } else {
            Self::Renderer(markers)
        }
    }

    fn renderer(&self) -> Option<GpuFrame> {
        match self {
            Self::Renderer(markers) => markers.begin_gpu_frame(),
            _ => None,
        }
    }

    fn presentation(&self) -> Option<GpuFrame> {
        match self {
            Self::Presentation(markers) => markers.begin_gpu_frame(),
            _ => None,
        }
    }
}

/// The timestamps of one renderer.
#[derive(Default)]
pub(super) struct CaptureTimer {
    source: CaptureSource,
    /// `None` until a frame is timed, and on a device without timestamp queries.
    timer: Option<GpuTimer>,
    /// A frame is being timed.
    open: bool,
}

impl CaptureTimer {
    /// Starts timing a frame; false when frames are not timed or one already is.
    fn begin(&mut self, gpu: &GpuContext) -> bool {
        if self.open {
            return false;
        }
        let Some(frame) = self.source.renderer() else {
            return false;
        };
        if self.timer.is_none() {
            self.timer = GpuTimer::new(gpu);
        }
        let Some(timer) = &mut self.timer else {
            return false;
        };
        // Publishes the times of the earlier frames that arrived since.
        timer.drain(|_, _| {});
        timer.begin(gpu, 0, Some(frame));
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
    /// Bind an app when creating its window on either presentation thread.
    pub(crate) fn set_capture_source(&mut self, source: CaptureSource) {
        self.capture_timer = CaptureTimer {
            source,
            ..Default::default()
        };
    }

    /// Optional CSV recipient for the swapchain's existing pair of timestamps.
    pub(crate) fn presentation_capture(&self) -> Option<GpuFrame> {
        self.capture_timer.source.presentation()
    }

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
    fn a_csv_frame_uses_only_one_timer_and_ends_with_its_run() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("run.csv");
        let mut app = EngineApp::new();
        app.start_capture(Some(&path), None).unwrap();
        let shared = CaptureSource::new(app.markers(), true);
        let dedicated = CaptureSource::new(app.markers(), false);
        assert!(shared.renderer().is_none());
        shared.presentation().unwrap().finish(1_000_000);
        app.tick(0.1).unwrap();
        assert!(dedicated.presentation().is_none());
        dedicated.renderer().unwrap().finish(2_000_000);
        app.tick(0.1).unwrap();
        app.shutdown().unwrap();
        assert!(shared.presentation().is_none());
        assert!(dedicated.renderer().is_none());
        let next = CaptureSource::new(EngineApp::new().markers(), false);
        assert!(next.renderer().is_none() && next.presentation().is_none());
        let csv = std::fs::read_to_string(path).unwrap();
        let times: Vec<_> = csv
            .lines()
            .skip(1)
            .map(|line| line.split(',').nth(3).unwrap())
            .collect();
        assert_eq!(times, ["1.000000", "2.000000"]);
    }

    #[test]
    #[ignore = "requires a real GPU adapter with timestamp queries"]
    fn a_rendered_frame_puts_its_gpu_time_in_the_csv_without_frame_timing() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("run.csv");
        let mut app = EngineApp::new();
        app.start_capture(Some(&path), None).unwrap();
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
        renderer.set_capture_source(CaptureSource::new(app.markers(), false));
        let frame = RenderFrame {
            camera: Camera2D {
                logical_size: [64, 64],
                ..Default::default()
            },
            draws: vec![],
        };
        // Each render publishes the time of the one before.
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
