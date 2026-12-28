//! Volumes used for cell carving and cost overlays.
use super::*;

/// The volume of a dynamic obstacle carved out of a [`NavOverlay`].
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DynamicShape {
    /// An axis-aligned box.
    Box {
        /// Minimum corner; no coordinate may exceed the matching `max` one.
        min: [f32; 3],
        /// Maximum corner.
        max: [f32; 3],
    },
    /// A vertical cylinder; `base` is the centre of the bottom disc.
    Cylinder {
        /// Centre of the bottom disc.
        base: [f32; 3],
        /// Radius, `0..=10_000`.
        radius: f32,
        /// Height above `base`, `0..=10_000`.
        height: f32,
    },
}
impl DynamicShape {
    pub(super) fn validate(self) -> Result<()> {
        match self {
            Self::Box { min, max } => ensure!(
                valid_point(min) && valid_point(max) && (0..3).all(|i| min[i] <= max[i]),
                Error::Invalid("invalid obstacle box")
            ),
            Self::Cylinder {
                base,
                radius,
                height,
            } => ensure!(
                valid_point(base)
                    && radius.is_finite()
                    && (0.0..=10_000.).contains(&radius)
                    && height.is_finite()
                    && (0.0..=10_000.).contains(&height),
                Error::Invalid("invalid obstacle cylinder")
            ),
        }
        Ok(())
    }
    pub(super) fn y_range(self) -> (f32, f32) {
        match self {
            Self::Box { min, max } => (min[1], max[1]),
            Self::Cylinder { base, height, .. } => (base[1], base[1] + height),
        }
    }
    /// XZ bounds inflated by `margin`.
    pub(super) fn bounds(self, margin: f32) -> (Vec2, Vec2) {
        match self {
            Self::Box { min, max } => (
                Vec2::new(min[0], min[2]) - Vec2::splat(margin),
                Vec2::new(max[0], max[2]) + Vec2::splat(margin),
            ),
            Self::Cylinder { base, radius, .. } => {
                let c = Vec2::new(base[0], base[2]);
                let r = Vec2::splat(radius + margin);
                (c - r, c + r)
            }
        }
    }
    pub(super) fn overlaps_cell(self, margin: f32, lo: Vec2, hi: Vec2) -> bool {
        match self {
            Self::Box { .. } => {
                let (bmin, bmax) = self.bounds(margin);
                hi.x > bmin.x + EPS
                    && lo.x < bmax.x - EPS
                    && hi.y > bmin.y + EPS
                    && lo.y < bmax.y - EPS
            }
            Self::Cylinder { base, radius, .. } => {
                let c = Vec2::new(base[0], base[2]);
                let q = c.clamp(lo, hi);
                q.distance(c) < radius + margin - EPS
            }
        }
    }
}
