//! The 3D camera: matrices and the pipeline view of a frame's Camera3D.

use crate::error::{Result, ensure};
use engine_project::rendering3d::{CameraInstance3D, Projection3D};
use engine_render_pipeline::{FeatureOverrides, ViewData, ViewId};
use glam::{Mat4, Vec3};

/// Clip-from-world matrix of a 3D camera for a target of `aspect` (width / height).
///
/// # Errors
///
/// Returns an error if the camera transform is singular, its projection is invalid, or
/// the matrix overflows.
pub fn camera_matrix(camera: &CameraInstance3D, aspect: f32) -> Result<Mat4> {
    let world = Mat4::from_cols_array_2d(&camera.world);
    ensure!(
        world.is_finite() && world.determinant().abs() > 1e-8,
        "camera transform is singular"
    );
    let matrix = camera_projection(camera, aspect)? * world.inverse();
    ensure!(matrix.is_finite(), "camera matrix overflow");
    Ok(matrix)
}

/// The view-to-clip projection of [`camera_matrix`] (depth 0..1, not inverted).
pub(crate) fn camera_projection(camera: &CameraInstance3D, aspect: f32) -> Result<Mat4> {
    camera.camera.validate()?;
    ensure!(aspect.is_finite() && aspect > 0.0, "invalid camera aspect");
    Ok(match camera.camera.projection {
        Projection3D::Perspective {
            fov_y_radians,
            near,
            far,
        } => glam::camera::rh::proj::directx::perspective(fov_y_radians, aspect, near, far),
        Projection3D::Orthographic { height, near, far } => {
            glam::camera::rh::proj::directx::orthographic(
                -height * aspect * 0.5,
                height * aspect * 0.5,
                -height * 0.5,
                height * 0.5,
                near,
                far,
            )
        }
    })
}

/// The active camera's view: projection aspect of the output (3D viewport)
/// size, `render` size targets, and the camera's authored feature overrides.
pub(crate) fn camera_view(
    camera: &CameraInstance3D,
    id: ViewId,
    render: [u32; 2],
    output: [u32; 2],
) -> Result<ViewData> {
    let projection = camera_projection(camera, output[0] as f32 / output[1] as f32)?;
    let world = Mat4::from_cols_array_2d(&camera.world);
    let mut view = ViewData::new(id, world, projection, render, output)?;
    view.ambient = Vec3::splat(camera.camera.lighting.ambient);
    view.features = FeatureOverrides(camera.camera.effective_render_features());
    Ok(view)
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_project::rendering3d::Camera3D;

    #[test]
    fn ultrawide_preserves_vertical_framing_and_reveals_distinct_horizontal_extents() {
        for projection in [
            Projection3D::default(),
            Projection3D::Orthographic {
                height: 10.0,
                near: 0.1,
                far: 100.0,
            },
        ] {
            let camera = CameraInstance3D {
                camera: Camera3D {
                    projection,
                    ..Default::default()
                },
                world: Mat4::IDENTITY.to_cols_array_2d(),
            };
            let base = camera_matrix(&camera, 16.0 / 9.0).unwrap();
            for (width, height, aspect) in [(2560, 1080, 64.0 / 27.0), (3440, 1440, 43.0 / 18.0)] {
                let (_, rect) = crate::SceneFraming::default()
                    .fit(&Default::default(), width, height)
                    .unwrap();
                let view = camera_view(
                    &camera,
                    ViewId::MAIN,
                    [1280, 720],
                    [rect.width, rect.height],
                )
                .unwrap();
                let matrix = view.clip_from_world();
                assert_eq!(matrix.y_axis, base.y_axis);
                assert!(matrix.x_axis.x < base.x_axis.x);
                assert!((matrix.y_axis.y / matrix.x_axis.x - aspect).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn camera_views_carry_projection_ambient_and_overrides() {
        let mut camera = CameraInstance3D {
            camera: Camera3D::default(),
            world: Mat4::from_translation(Vec3::new(1.0, 2.0, 3.0)).to_cols_array_2d(),
        };
        camera
            .camera
            .render_features
            .insert("engine.opaque".into(), false);
        let view = camera_view(&camera, ViewId::MAIN, [320, 180], [640, 360]).unwrap();
        let expected = camera_matrix(&camera, 640.0 / 360.0).unwrap();
        assert!(view.clip_from_world().abs_diff_eq(expected, 1e-5));
        assert_eq!(view.ambient, Vec3::splat(0.08));
        assert_eq!(view.features.get("engine.opaque"), Some(false));
        assert_eq!(view.render_size, [320, 180]);
    }
}
