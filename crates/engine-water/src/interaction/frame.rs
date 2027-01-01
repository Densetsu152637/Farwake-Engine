//! Read-only interaction output released to renderers without exposing solver storage.
use super::{InteractionSample, InteractionSettings};
use glam::Vec2;
use std::sync::Arc;

/// The samples and settings of one completed interaction step. Frames held by a
/// renderer stay unchanged as the field continues advancing.
#[derive(Clone, Debug, PartialEq)]
pub struct InteractionFrame {
    pub(super) settings: Arc<InteractionSettings>,
    pub(super) texels: Vec<[f32; 4]>,
    pub(super) revision: u64,
}

impl InteractionFrame {
    pub(super) fn new(settings: Arc<InteractionSettings>) -> Self {
        let count = settings.resolution.pow(2) as usize;
        Self {
            settings,
            texels: vec![[0.0; 4]; count],
            revision: 0,
        }
    }

    /// The validated settings shared by frames of this field.
    #[must_use]
    pub fn settings(&self) -> &InteractionSettings {
        &self.settings
    }

    /// The samples, row-major along X then Z, as `(height, foam, deep foam, 0)`.
    #[must_use]
    pub fn texels(&self) -> &[[f32; 4]] {
        &self.texels
    }

    /// Changes whenever the samples did.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Bilinear sample at water-local `p`; nothing outside the grid. `water.wgsl`
    /// (`field_sample`) computes the same.
    #[must_use]
    pub fn sample(&self, p: Vec2) -> InteractionSample {
        if !p.is_finite() {
            return InteractionSample::default();
        }
        let n = self.settings.resolution as usize;
        let at = (p - self.settings.corner()) / self.settings.cell();
        if !(at.min_element() >= 0.0 && at.max_element() <= n as f32) {
            return InteractionSample::default();
        }
        let at = (at - Vec2::splat(0.5)).clamp(Vec2::ZERO, Vec2::splat(n as f32 - 1.0));
        let (x, z) = (at.x as usize, at.y as usize);
        let f = at - Vec2::new(x as f32, z as f32);
        let texel = |x: usize, z: usize, c: usize| self.texels[z.min(n - 1) * n + x.min(n - 1)][c];
        let value = |c: usize| {
            let top = texel(x, z, c) + (texel(x + 1, z, c) - texel(x, z, c)) * f.x;
            let bottom = texel(x, z + 1, c) + (texel(x + 1, z + 1, c) - texel(x, z + 1, c)) * f.x;
            top + (bottom - top) * f.y
        };
        InteractionSample {
            height: value(0),
            foam: value(1),
            deep_foam: value(2),
        }
    }

    /// The slope `(dh/dx, dh/dz)` of the added height at `p`.
    #[must_use]
    pub fn slope(&self, p: Vec2) -> Vec2 {
        let cell = self.settings.cell();
        let h = |d: Vec2| self.sample(p + d).height;
        Vec2::new(
            (h(Vec2::new(cell.x, 0.0)) - h(Vec2::new(-cell.x, 0.0))) / (2.0 * cell.x),
            (h(Vec2::new(0.0, cell.y)) - h(Vec2::new(0.0, -cell.y))) / (2.0 * cell.y),
        )
    }

    pub(super) fn add_foam(&mut self, dt: f32, breaking: impl Fn(Vec2) -> f32) {
        for source in &self.settings.foam_sources {
            self.settings
                .each_near(Vec2::from(source.center), source.radius, |i, weight| {
                    let added = source.rate * dt * weight;
                    let texel = &mut self.texels[i];
                    texel[1] = (texel[1] + added * (1.0 - source.deep)).min(1.0);
                    texel[2] = (texel[2] + added * source.deep).min(1.0);
                });
        }
        if self.settings.breaking_foam > 0.0 {
            for (i, texel) in self.texels.iter_mut().enumerate() {
                let added = breaking(self.settings.position(i)).clamp(0.0, 1.0)
                    * self.settings.breaking_foam
                    * dt;
                texel[1] = (texel[1] + added).min(1.0);
                texel[2] = (texel[2] + added * 0.5).min(1.0);
            }
        }
    }
}
