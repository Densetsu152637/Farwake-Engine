//! Checked authoring and validated sampling of local water deformers.
use super::{MAX_DEFORMER_TEXTURE, fail, finite};
use crate::{Error, Result};
use glam::Vec2;
use serde::{Deserialize, Serialize};

/// The outline of a deformer without a texture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeformerShape {
    /// A smooth elliptic hump (a bow wave) or, with a negative amplitude, a hollow.
    #[default]
    Bump,
    /// Crests across local Z travelling toward +Z inside a rectangle (a shore wave).
    Ridge,
}

/// Heights of a texture deformer, row-major from (-x, -z).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DeformerTexture {
    /// Texels along local X.
    pub width: u32,
    /// Texels along local Z.
    pub height: u32,
    /// `width * height` values in `-1..=1`, scaled by the deformer's amplitude.
    pub values: Vec<f32>,
}

impl DeformerTexture {
    /// Bilinear value at `uv` in `0..=1`.
    fn sample(&self, uv: Vec2) -> f32 {
        let size = Vec2::new(self.width as f32, self.height as f32);
        let at = (uv * size - Vec2::splat(0.5)).clamp(Vec2::ZERO, size - Vec2::ONE);
        let (x, z) = (at.x as usize, at.y as usize);
        let f = at - Vec2::new(x as f32, z as f32);
        let (w, h) = (self.width as usize, self.height as usize);
        let texel = |x: usize, z: usize| self.values[z.min(h - 1) * w + x.min(w - 1)];
        let top = texel(x, z) + (texel(x + 1, z) - texel(x, z)) * f.x;
        let bottom = texel(x, z + 1) + (texel(x + 1, z + 1) - texel(x, z + 1)) * f.x;
        top + (bottom - top) * f.y
    }
}

/// A local, authored change of the surface height.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Deformer {
    /// Centre in water-local X and Z.
    pub center: [f32; 2],
    /// Half size along the deformer's own X and Z (m).
    pub half_extent: [f32; 2],
    /// Rotation about Y.
    pub yaw_degrees: f32,
    /// Peak height in metres; negative lowers the surface.
    pub amplitude: f32,
    /// Outline, when there is no texture.
    pub shape: DeformerShape,
    /// Crest spacing of a ridge (m).
    pub wavelength: f32,
    /// Crest speed of a ridge (m/s).
    pub speed: f32,
    /// Heights over the rectangle instead of `shape`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub texture: Option<DeformerTexture>,
}

impl Default for Deformer {
    fn default() -> Self {
        Self {
            center: [0.0; 2],
            half_extent: [2.0; 2],
            yaw_degrees: 0.0,
            amplitude: 0.25,
            shape: DeformerShape::Bump,
            wavelength: 4.0,
            speed: 1.0,
            texture: None,
        }
    }
}

impl Deformer {
    pub(super) fn validate(&self) -> Result<()> {
        if let Some(t) = &self.texture {
            let side = 1..=MAX_DEFORMER_TEXTURE;
            if !side.contains(&t.width)
                || !side.contains(&t.height)
                || t.values.len() != (t.width * t.height) as usize
                || !t.values.iter().all(|v| (-1.0..=1.0).contains(v))
            {
                return fail(
                    "water.interaction.deformer_texture",
                    format!(
                        "deformer textures are at most {MAX_DEFORMER_TEXTURE} texels per side, with width * height values in -1..=1"
                    ),
                );
            }
        }
        if !finite(&self.center)
            || !finite(&[self.yaw_degrees, self.amplitude, self.speed])
            || !self
                .half_extent
                .iter()
                .all(|h| (0.01..=10_000.0).contains(h))
            || !(0.1..=10_000.0).contains(&self.wavelength)
        {
            return fail(
                "water.interaction.invalid",
                "a deformer value is out of range",
            );
        }
        Ok(())
    }

    /// Height added at water-local `p` at `time` seconds.
    ///
    /// # Errors
    ///
    /// Returns `water.interaction.deformer_texture` for malformed texture data and
    /// `water.interaction.invalid` for other invalid settings or non-finite queries.
    pub fn height(&self, p: Vec2, time: f64) -> Result<f32> {
        self.validate()?;
        if !p.is_finite() || !time.is_finite() {
            return Err(Error::new(
                "water.interaction.invalid",
                "deformer coordinates and time must be finite",
            ));
        }
        let height = self.height_validated(p, time);
        if !height.is_finite() {
            return Err(Error::new(
                "water.interaction.invalid",
                "deformer height exceeds its finite range",
            ));
        }
        Ok(height)
    }

    /// The field validates each texture once before entering the per-cell loop.
    pub(super) fn height_validated(&self, p: Vec2, time: f64) -> f32 {
        let (sin, cos) = self.yaw_degrees.to_radians().sin_cos();
        let d = p - Vec2::from(self.center);
        // Into the deformer's frame (the inverse of a rotation about +Y).
        let local = Vec2::new(cos * d.x - sin * d.y, sin * d.x + cos * d.y);
        let q = local / Vec2::from(self.half_extent);
        let inside = q.abs().max_element() < 1.0;
        if let Some(texture) = &self.texture {
            return if inside {
                self.amplitude * texture.sample(q * 0.5 + Vec2::splat(0.5))
            } else {
                0.0
            };
        }
        let fall = |r: f32| {
            let c = (r.min(1.0) * std::f32::consts::FRAC_PI_2).cos();
            c * c
        };
        match self.shape {
            DeformerShape::Bump => self.amplitude * fall(q.length()),
            DeformerShape::Ridge if inside => {
                let travel =
                    (f64::from(self.speed) * time).rem_euclid(f64::from(self.wavelength)) as f32;
                let phase = std::f32::consts::TAU * (local.y - travel) / self.wavelength;
                self.amplitude * phase.cos() * fall(q.x.abs()) * fall(q.y.abs())
            }
            DeformerShape::Ridge => 0.0,
        }
    }
}
