//! Optional effects for a [`crate::WaterSurface`], including exclusion volumes.
//!
//! In 0.13, omitting these settings is equivalent to using `WaterEffects::default()`.
//! Both leave all optional effects off. The GPU renderer still applies the waterline
//! corrections to existing scenes. Submerged glass, transparent meshes and particles
//! can show through the surface. When the camera looks up from underwater, air above
//! the surface no longer counts toward water absorption.
use crate::{Error, InteractionFrame, Result};
use glam::{Mat4, Vec3};
use std::sync::Arc;

/// Most exclusion volumes per water body (the size of the shader's array).
pub const MAX_EXCLUSION_VOLUMES: usize = 8;

/// A box in which there is no water: a hull interior or a dry cave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExclusionBox {
    /// Rigid transform from water-local space into the box's frame.
    pub box_from_water: Mat4,
    /// Half size of the box in its own frame (m).
    pub half_extent: Vec3,
}

impl ExclusionBox {
    /// Whether the water-local point `p` is inside the box.
    #[must_use]
    pub fn contains(&self, p: Vec3) -> bool {
        let q = self.box_from_water.transform_point3(p).abs();
        q.x <= self.half_extent.x && q.y <= self.half_extent.y && q.z <= self.half_extent.z
    }
}

/// The camera-centred grid of an ocean: fine cells around the camera, coarse cells far
/// away, reaching `reach` metres in every direction (toward the horizon).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LodGrid {
    /// Half size of the finely spaced area around the camera (m).
    pub near_extent: f32,
    /// Distance from the camera to the grid's edge (m).
    pub reach: f32,
}

impl LodGrid {
    /// The camera-relative offset of grid coordinate `u` in `-1..=1` along one axis. Spacing
    /// grows with `|u|`. The grid stays one connected lattice, so it has no cracks.
    /// `water.wgsl` (`lod_offset`) computes the same.
    #[must_use]
    pub fn offset(&self, u: f32) -> f32 {
        let far = (self.reach - self.near_extent).max(0.0);
        let u2 = u * u;
        u * self.near_extent + u.signum() * far * u2 * u2 * u2
    }

    /// The step the grid centre snaps to on a grid of `cells` cells per side: the cell size at
    /// the camera, so near vertices do not swim as the camera moves.
    #[must_use]
    pub fn snap(&self, cells: u32) -> f32 {
        2.0 * self.near_extent / cells.max(1) as f32
    }
}

/// The effects of one water body at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaterEffects {
    /// Volumes without water, at most [`MAX_EXCLUSION_VOLUMES`].
    pub exclusions: Vec<ExclusionBox>,
    /// Screen-space reflections, with the sky environment map where the trace misses.
    pub reflections: bool,
    /// Strength of the sun-direction-dependent in-scattered light (0 = off).
    pub scattering: f32,
    /// The camera-centred level-of-detail grid; `None` draws the authored grid.
    pub lod: Option<LodGrid>,
    /// Ripples, wakes, deformers and foam; `None` when interaction is off.
    pub interaction: Option<Arc<InteractionFrame>>,
}

impl WaterEffects {
    /// Whether nothing differs from a body without effects.
    #[must_use]
    pub fn is_off(&self) -> bool {
        *self == Self::default()
    }

    /// Whether the water-local point `p` is inside an exclusion volume.
    #[must_use]
    pub fn excludes(&self, p: Vec3) -> bool {
        self.exclusions.iter().any(|b| b.contains(p))
    }

    /// Checks the caps and ranges.
    ///
    /// # Errors
    ///
    /// `water.exclusion.count`, `water.exclusion.invalid`, `water.scattering.invalid` or
    /// `water.lod.invalid`.
    pub fn validate(&self) -> Result<()> {
        if self.exclusions.len() > MAX_EXCLUSION_VOLUMES {
            return Err(Error::new(
                "water.exclusion.count",
                format!("at most {MAX_EXCLUSION_VOLUMES} exclusion volumes per water body"),
            ));
        }
        if self.exclusions.iter().any(|b| {
            !b.box_from_water.is_finite()
                || !b.half_extent.is_finite()
                || b.half_extent.min_element() <= 0.0
        }) {
            return Err(Error::new(
                "water.exclusion.invalid",
                "exclusion volumes need finite transforms and positive half extents",
            ));
        }
        if !(0.0..=8.0).contains(&self.scattering) {
            return Err(Error::new(
                "water.scattering.invalid",
                "scattering must be within 0..=8",
            ));
        }
        if let Some(lod) = self.lod
            && !((1.0..=10_000.0).contains(&lod.near_extent)
                && (lod.near_extent..=100_000.0).contains(&lod.reach))
        {
            return Err(Error::new(
                "water.lod.invalid",
                "lod near_extent must be within 1..=10000 m and reach within near_extent..=100000 m",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exclusion_box_contains_points_in_its_own_frame() {
        let volume = ExclusionBox {
            box_from_water: (Mat4::from_translation(Vec3::new(4.0, -1.0, 0.0))
                * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2))
            .inverse(),
            half_extent: Vec3::new(3.0, 1.0, 0.5),
        };
        // The box's long axis points along water Z after the quarter turn.
        assert!(volume.contains(Vec3::new(4.0, -1.0, 2.5)));
        assert!(!volume.contains(Vec3::new(6.5, -1.0, 0.0)));
        assert!(!volume.contains(Vec3::new(4.0, 0.5, 0.0)));
    }

    #[test]
    fn lod_grid_has_fewer_vertices_at_distance_and_reaches_its_edge() {
        let lod = LodGrid {
            near_extent: 32.0,
            reach: 5000.0,
        };
        let cells = 64u32;
        let line: Vec<f32> = (0..=cells)
            .map(|i| lod.offset(i as f32 / cells as f32 * 2.0 - 1.0))
            .collect();
        // One connected lattice: strictly increasing, edges at the reach.
        assert!(line.windows(2).all(|w| w[1] > w[0]), "{line:?}");
        assert!((line[0] + 5000.0).abs() < 0.5 && (line[cells as usize] - 5000.0).abs() < 0.5);
        // Vertices per metre fall with distance.
        let density = |lo: f32, hi: f32| {
            line.iter()
                .filter(|x| x.abs() >= lo && x.abs() < hi)
                .count() as f32
                / (hi - lo)
        };
        assert!(density(0.0, 16.0) > 4.0 * density(1000.0, 3000.0));
        // The spacing next to the camera is the snap step.
        let mid = cells as usize / 2;
        assert!((line[mid + 1] - line[mid] - lod.snap(cells)).abs() < 0.05);
    }

    #[test]
    fn effects_over_the_exclusion_cap_are_rejected_with_a_named_error() {
        let volume = ExclusionBox {
            box_from_water: Mat4::IDENTITY,
            half_extent: Vec3::ONE,
        };
        let mut effects = WaterEffects {
            exclusions: vec![volume; MAX_EXCLUSION_VOLUMES],
            ..Default::default()
        };
        assert!(effects.validate().is_ok());
        effects.exclusions.push(volume);
        assert_eq!(
            effects.validate().unwrap_err().code,
            "water.exclusion.count"
        );
    }
}
