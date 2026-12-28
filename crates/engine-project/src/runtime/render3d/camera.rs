//! Camera extraction: the active 3D camera, its effective settings and its culling.
use super::*;
use crate::runtime::cull::Culler;
use glam::Mat4;

/// The first active camera in stable authored-ID order.
pub(in crate::runtime) fn active_camera3d(world: &World) -> Option<(Entity, &Camera3D)> {
    crate::walk::with::<Camera3D>(world)
        .filter_map(|entity| {
            entity
                .get::<Camera3D>()
                .filter(|camera| camera.active)
                .map(|camera| {
                    let key = entity
                        .get::<AuthoredId>()
                        .map(|id| id.id.clone())
                        .unwrap_or_else(|| entity.id().to_bits().to_string());
                    (key, entity.id(), camera)
                })
        })
        .min_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, entity, camera)| (entity, camera))
}

/// The camera as the frame carries it: validated, with the native upscaler and frame
/// generation overrides applied.
pub(super) fn frame_camera(world: &World, camera: &Camera3D) -> Result<Camera3D> {
    camera.validate()?;
    let mut camera = camera.clone();
    camera.upscaler = effective_upscaler(world, &camera);
    camera.frame_generation = effective_frame_generation(world, &camera);
    Ok(camera)
}

/// A native override wins over the camera's authored request.
pub(super) fn effective_upscaler(world: &World, camera: &Camera3D) -> UpscalerSettings {
    world
        .get_resource::<UpscalerControl>()
        .and_then(|control| control.override_settings)
        .unwrap_or(camera.upscaler)
}

/// A valid native override wins over the camera's authored request.
pub(super) fn effective_frame_generation(
    world: &World,
    camera: &Camera3D,
) -> FrameGenerationSettings {
    world
        .get_resource::<FrameGenerationControl>()
        .and_then(|control| control.override_settings)
        .filter(|settings| settings.validate().is_ok())
        .unwrap_or(camera.frame_generation)
}

impl Runtime {
    /// The culling of this frame, if it is culled: the frustum of the active camera and the
    /// shadow casters (see the `cull` module).
    pub(super) fn culler(
        &self,
        world: &World,
        camera_entity: Entity,
        camera: &Camera3D,
        camera_world: &[[f32; 4]; 4],
        lights: &[crate::lights::LightInstance3D],
    ) -> Option<Culler> {
        // Ray tracing reaches geometry the camera does not see; an XR host draws the frame
        // from the eyes, not from the camera.
        let unsafe_to_cull = !self.frustum_culling.get()
            || camera.path_tracing.is_some()
            || world
                .get::<crate::raytracing::RayTracing>(camera_entity)
                .is_some()
            || world.contains_resource::<crate::xr::XrTracking>()
            || crate::walk::with::<crate::xr::XrSettings>(world).any(|entity| {
                entity
                    .get::<crate::xr::XrSettings>()
                    .is_some_and(|settings| settings.enabled)
            });
        Culler::new(
            camera,
            &Mat4::from_cols_array_2d(camera_world),
            lights,
            unsafe_to_cull,
        )
    }
}
