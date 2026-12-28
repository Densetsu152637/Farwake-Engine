//! A hierarchy with non-uniform parent scale can shear a rigid child's world matrix.
//! Only decompose a changing basis when both endpoints are representable as scale and rotation.

use super::{Matrix, TELEPORT_UNITS_3D};
use glam::{Mat4, Quat, Vec3};

const TELEPORT_RADIANS: f32 = std::f32::consts::FRAC_PI_2;
// Allow roundoff from composing parent transforms, independently of the scale of each axis.
const ORTHOGONAL_TOLERANCE: f32 = 1.0e-5;

struct Basis {
    scale: Vec3,
    rotation: Quat,
}

fn decompose(matrix: Mat4) -> Option<Basis> {
    let x = matrix.x_axis.truncate().try_normalize()?;
    let y = matrix.y_axis.truncate().try_normalize()?;
    let z = matrix.z_axis.truncate().try_normalize()?;
    if x.dot(y).abs() > ORTHOGONAL_TOLERANCE
        || x.dot(z).abs() > ORTHOGONAL_TOLERANCE
        || y.dot(z).abs() > ORTHOGONAL_TOLERANCE
    {
        return None;
    }
    let (scale, rotation, _) = matrix.to_scale_rotation_translation();
    Some(Basis { scale, rotation })
}

enum BasisBlend {
    Fixed,
    Changing(Basis, Basis),
}

/// A missing blend snaps the entire pose, including an independent translation track.
fn transition(previous: &Matrix, current: &Matrix, ticks: u64) -> Option<BasisBlend> {
    if previous == current {
        return Some(BasisBlend::Fixed);
    }
    let old = Mat4::from_cols_array_2d(previous);
    let new = Mat4::from_cols_array_2d(current);
    let ticks = ticks as f32;
    if !old.is_finite()
        || !new.is_finite()
        || old.w_axis.truncate().distance(new.w_axis.truncate()) > TELEPORT_UNITS_3D * ticks
    {
        return None;
    }
    let determinants = [old.determinant(), new.determinant()];
    if determinants.iter().any(|d| !d.is_finite() || *d == 0.0)
        || determinants[0].signum() != determinants[1].signum()
    {
        return None;
    }
    if previous[..3] == current[..3] {
        return Some(BasisBlend::Fixed);
    }
    let from = decompose(old)?;
    let to = decompose(new)?;
    (from.rotation.angle_between(to.rotation) <= TELEPORT_RADIANS * ticks)
        .then_some(BasisBlend::Changing(from, to))
}

/// Whether the pose must snap, even if its translation track alone would permit a blend.
pub(super) fn discontinuous(previous: &Matrix, current: &Matrix, ticks: u64) -> bool {
    transition(previous, current, ticks).is_none()
}

/// Return a blended pose or leave the current tick untouched for a stationary draw or a cut.
pub(super) fn blend_pose(
    previous: &Matrix,
    current: &Matrix,
    alpha: f32,
    ticks: u64,
) -> Option<Matrix> {
    if previous == current {
        return None;
    }
    let blend = transition(previous, current, ticks)?;
    if alpha == 0.0 {
        return Some(*previous);
    }
    let translation = Vec3::from_slice(&previous[3]).lerp(Vec3::from_slice(&current[3]), alpha);
    match blend {
        BasisBlend::Fixed => {
            let mut model = *current;
            model[3][..3].copy_from_slice(&translation.to_array());
            Some(model)
        }
        BasisBlend::Changing(from, to) => Some(
            Mat4::from_scale_rotation_translation(
                from.scale.lerp(to.scale, alpha),
                from.rotation.slerp(to.rotation, alpha),
                translation,
            )
            .to_cols_array_2d(),
        ),
    }
}
