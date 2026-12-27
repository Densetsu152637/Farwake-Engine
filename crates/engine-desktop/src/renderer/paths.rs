//! Main-camera transport. Feed one linear HDR source to the ordinary desktop
//! post chain so SDR, HDR, sprites and overlay features retain their ordering.
mod history;
mod inputs;
mod resolve;

use super::{GpuRenderer, RenderStats, host::UpscaleOwner, scene3d};
use crate::error::{Context, Error, Result};
use engine_core::bevy_ecs::world::World;
use engine_project::rendering3d::{
    CameraInstance3D, PathTracing3D, PathTracingStatus, SceneRenderFrame, bounded_upscaler_reason,
};
use engine_render_pipeline::{HostUpscale, OutputTarget, ViewId};
use engine_render_rt::PathTracerParams;
pub(super) use history::History;

pub(super) enum CameraPath {
    Rendered(RenderStats),
    Raster(Option<PathTracingStatus>),
}

fn fallback(settings: PathTracing3D, error: Error) -> PathTracingStatus {
    PathTracingStatus {
        resolution: [0; 2],
        samples: 0,
        target_samples: settings.samples,
        fallback_reason: Some(bounded_upscaler_reason(&format!("{error:#}"))),
    }
}

impl GpuRenderer {
    /// Render a stationary screenshot to the camera sample target. Other modes
    /// and unsupported cameras draw one ordinary frame. Each additional sample
    /// waits for the previous submission so capture never floods the queue.
    ///
    /// # Errors
    /// Returns a rendering or GPU error if capture fails.
    ///
    /// # Panics
    /// Only on an internal invariant failure as in [`Self::render_scene`].
    pub fn render_screenshot(
        &mut self,
        frame: &SceneRenderFrame,
        target: &wgpu::TextureView,
        world: Option<&World>,
    ) -> Result<RenderStats> {
        let mut stats = self.render_scene(frame, target, world)?;
        if let Some(status) = &self.status.path_tracing
            && status.fallback_reason.is_none()
        {
            for _ in status.samples..status.target_samples {
                self.gpu
                    .device
                    .poll(wgpu::PollType::Wait {
                        submission_index: None,
                        timeout: Some(std::time::Duration::from_secs(10)),
                    })
                    .map_err(Error::external)?;
                stats = self.render_scene(frame, target, world)?;
                if self
                    .status
                    .path_tracing
                    .as_ref()
                    .is_none_or(|s| s.fallback_reason.is_some())
                {
                    break;
                }
            }
        }
        Ok(stats)
    }

    pub(super) fn try_paths(
        &mut self,
        frame: &SceneRenderFrame,
        target: &wgpu::TextureView,
        world: Option<&World>,
    ) -> Result<CameraPath> {
        let Some((camera, settings)) = frame
            .camera3d
            .as_ref()
            .and_then(|c| Some((c, c.camera.path_tracing?)))
        else {
            self.paths = None;
            return Ok(CameraPath::Raster(None));
        };
        let viewport = self
            .sprites
            .scene_viewport(frame, (self.info.width, self.info.height))?;
        let output = self.output_target(target, viewport);
        let size = [viewport.width, viewport.height];
        let (source, status) = match inputs::supported_world(world)
            .and_then(|()| self.prepare_paths(frame, camera, settings, size))
        {
            Ok(prepared) => prepared,
            Err(error) => {
                self.paths = None;
                return Ok(CameraPath::Raster(Some(fallback(settings, error))));
            }
        };
        let stats = self.present_paths(frame, source, &output, world)?;
        self.status.path_tracing = Some(status);
        self.upscaler.native(camera.camera.upscaler);
        Ok(CameraPath::Rendered(stats))
    }

    fn prepare_paths(
        &mut self,
        frame: &SceneRenderFrame,
        camera: &CameraInstance3D,
        settings: PathTracing3D,
        output: [u32; 2],
    ) -> Result<(wgpu::TextureView, PathTracingStatus)> {
        // A host may tick particles that no scene entity describes.
        if self
            .particle_report()
            .is_some_and(|report| !report.emitters.is_empty())
        {
            return Err(Error::Invalid(
                "Path tracing does not support GPU particles".into(),
            ));
        }
        let size = settings.resolution(output)?;
        let matrix = scene3d::camera_matrix(camera, output[0] as f32 / output[1] as f32)?;
        let current = self
            .paths
            .as_ref()
            .is_some_and(|history| history.is_current(frame, camera));
        let limits = self.gpu.device.limits();
        let rt = inputs::admit(frame, &camera.camera, &limits, current, || {
            let rt = self.rt.path_device(&self.gpu)?;
            if let Some(history) = &mut self.paths
                && history.tracer.size() == (size[0], size[1])
                && history.resolve.size == output
            {
                history.sync(&rt, frame, camera)?;
            } else {
                self.paths = None;
                self.paths = Some(Box::new(History::new(&rt, frame, camera, size, output)?));
            }
            Ok(rt)
        })?;
        let history = self.paths.as_mut().context("missing camera history")?;
        if self.native_reset {
            history.tracer.reset();
        }
        if history.tracer.frame_count() < settings.samples {
            let ambient = [camera.camera.lighting.ambient; 3];
            let eye = glam::Mat4::from_cols_array_2d(&camera.world)
                .w_axis
                .truncate()
                .to_array();
            history.sample(
                &rt,
                &PathTracerParams {
                    inv_view_proj: matrix.inverse().to_cols_array_2d(),
                    eye,
                    sky_zenith: ambient,
                    sky_horizon: ambient,
                    max_bounces: settings.max_bounces,
                    ..Default::default()
                },
            )?;
        }
        let status = PathTracingStatus {
            resolution: size,
            samples: history.tracer.frame_count(),
            target_samples: settings.samples,
            fallback_reason: None,
        };
        Ok((history.resolve.output.clone(), status))
    }

    fn present_paths(
        &mut self,
        frame: &SceneRenderFrame,
        source: wgpu::TextureView,
        output: &OutputTarget,
        world: Option<&World>,
    ) -> Result<RenderStats> {
        let camera = frame.camera3d.as_ref().context("missing camera")?;
        let size = [output.viewport.width, output.viewport.height];
        let mut view = scene3d::camera_view(camera, ViewId::MAIN, size, size)?;
        view.reset_history = std::mem::take(&mut self.native_reset);
        let mut presentation = SceneRenderFrame::from(frame.sprites.clone());
        presentation.camera3d = frame.camera3d.clone();
        presentation.materials2d = frame.materials2d.clone();
        presentation.lighting2d = frame.lighting2d.clone();
        presentation.post = frame.post.clone();
        presentation.streams = frame.streams.clone();
        presentation.scene_time = frame.scene_time;
        presentation.applied_origin = frame.applied_origin;
        let mut hook = |_: &crate::GpuContext, _: &engine_render_pipeline::SceneTextures<'_>| {
            Ok(HostUpscale::Upscaled(source.clone()))
        };
        let (_, stats) = self.draw_3d(
            &presentation,
            view,
            output,
            world,
            true,
            UpscaleOwner::Hook(&mut hook),
        )?;
        Ok(stats)
    }
}
