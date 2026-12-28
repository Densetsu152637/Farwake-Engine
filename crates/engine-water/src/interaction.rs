//! Local interaction with the water on a bounded grid: ripples and wakes (a damped
//! shallow-water wave equation with reflecting edges), authored shape and texture deformers,
//! and persistent surface and deep foam. Heights are added to the water body's surface, on
//! the CPU for queries and buoyancy and, from the same samples, on the GPU.
//!
//! The field is deterministic: the same settings and the same calls give the same values.
use crate::{Error, Result};
use glam::Vec2;
use serde::{Deserialize, Serialize};

/// Most grid samples per side.
pub const MAX_GRID_RESOLUTION: u32 = 256;
/// Most deformers per water body.
pub const MAX_DEFORMERS: usize = 16;
/// Most texels per side of a deformer texture.
pub const MAX_DEFORMER_TEXTURE: u32 = 128;
/// Most placed foam sources per water body.
pub const MAX_FOAM_SOURCES: usize = 32;
/// Smallest grid cell (m).
const MIN_CELL: f32 = 0.05;
/// Largest wave-speed times step over cell size of one sub-step (stable below 0.707).
const COURANT: f32 = 0.5;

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
    /// Height added at water-local `p` at `time` seconds.
    #[must_use]
    pub fn height(&self, p: Vec2, time: f64) -> f32 {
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

/// A placed emitter of foam.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FoamSource {
    /// Centre in water-local X and Z.
    pub center: [f32; 2],
    /// Radius (m).
    pub radius: f32,
    /// Coverage added per second at the centre (0..=10).
    pub rate: f32,
    /// Share of it that goes below the surface as deep foam (0..=1).
    pub deep: f32,
}

impl Default for FoamSource {
    fn default() -> Self {
        Self {
            center: [0.0; 2],
            radius: 2.0,
            rate: 1.0,
            deep: 0.0,
        }
    }
}

/// The interaction settings of a water body.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct InteractionSettings {
    /// Off: the surface is unchanged and nothing is simulated.
    pub enabled: bool,
    /// Centre of the grid in water-local X and Z.
    pub center: [f32; 2],
    /// Side lengths of the grid (m).
    pub size: [f32; 2],
    /// Samples per side (8..=256).
    pub resolution: u32,
    /// Ripple speed (m/s, 0.1..=20).
    pub wave_speed: f32,
    /// Ripple decay per second (0..=20).
    pub damping: f32,
    /// Height a moving body adds per metre it travels (0..=1; 0: bodies leave no wake).
    pub body_strength: f32,
    /// Authored height deformers (at most 16).
    pub deformers: Vec<Deformer>,
    /// Placed foam emitters (at most 32).
    pub foam_sources: Vec<FoamSource>,
    /// Foam coverage per second where a wave crest breaks (0..=10).
    pub breaking_foam: f32,
    /// Time constant of surface foam decay (s).
    pub foam_seconds: f32,
    /// Time constant of deep foam decay (s).
    pub deep_foam_seconds: f32,
    /// Depth at which deep foam is seen (m).
    pub deep_foam_depth: f32,
}

impl Default for InteractionSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            center: [0.0; 2],
            size: [64.0; 2],
            resolution: 128,
            wave_speed: 4.0,
            damping: 0.4,
            body_strength: 0.15,
            deformers: Vec::new(),
            foam_sources: Vec::new(),
            breaking_foam: 0.0,
            foam_seconds: 6.0,
            deep_foam_seconds: 12.0,
            deep_foam_depth: 0.75,
        }
    }
}

fn fail(code: &'static str, message: impl Into<String>) -> Result<()> {
    Err(Error::new(code, message))
}

fn finite(values: &[f32]) -> bool {
    values.iter().all(|v| v.is_finite() && v.abs() <= 100_000.0)
}

impl InteractionSettings {
    /// Checks the caps and ranges.
    ///
    /// # Errors
    ///
    /// `water.interaction.resolution`, `water.interaction.deformers`,
    /// `water.interaction.deformer_texture`, `water.interaction.foam_sources` or
    /// `water.interaction.invalid`.
    pub fn validate(&self) -> Result<()> {
        if !(8..=MAX_GRID_RESOLUTION).contains(&self.resolution) {
            return fail(
                "water.interaction.resolution",
                format!("resolution must be within 8..={MAX_GRID_RESOLUTION}"),
            );
        }
        if self.deformers.len() > MAX_DEFORMERS {
            return fail(
                "water.interaction.deformers",
                format!("at most {MAX_DEFORMERS} deformers"),
            );
        }
        if self.foam_sources.len() > MAX_FOAM_SOURCES {
            return fail(
                "water.interaction.foam_sources",
                format!("at most {MAX_FOAM_SOURCES} foam sources"),
            );
        }
        for d in &self.deformers {
            if let Some(t) = &d.texture {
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
            if !finite(&d.center)
                || !finite(&[d.yaw_degrees, d.amplitude, d.speed])
                || !d.half_extent.iter().all(|h| (0.01..=10_000.0).contains(h))
                || !(0.1..=10_000.0).contains(&d.wavelength)
            {
                return fail(
                    "water.interaction.invalid",
                    "a deformer value is out of range",
                );
            }
        }
        if self.foam_sources.iter().any(|s| {
            !finite(&s.center)
                || !(0.01..=10_000.0).contains(&s.radius)
                || !(0.0..=10.0).contains(&s.rate)
                || !(0.0..=1.0).contains(&s.deep)
        }) {
            return fail(
                "water.interaction.invalid",
                "a foam source value is out of range",
            );
        }
        let cell_ok = self
            .size
            .iter()
            .all(|s| s.is_finite() && *s <= 10_000.0 && *s / self.resolution as f32 >= MIN_CELL);
        if !cell_ok
            || !finite(&self.center)
            || !(0.1..=20.0).contains(&self.wave_speed)
            || !(0.0..=20.0).contains(&self.damping)
            || !(0.0..=1.0).contains(&self.body_strength)
            || !(0.0..=10.0).contains(&self.breaking_foam)
            || !(0.1..=600.0).contains(&self.foam_seconds)
            || !(0.1..=600.0).contains(&self.deep_foam_seconds)
            || !(0.0..=100.0).contains(&self.deep_foam_depth)
        {
            return fail(
                "water.interaction.invalid",
                "size (cells of at least 0.05 m), wave_speed, damping, body_strength or foam settings are out of range",
            );
        }
        Ok(())
    }
}

/// What the field adds at one position.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InteractionSample {
    /// Height added to the surface (ripples, wakes and deformers).
    pub height: f32,
    /// Surface foam coverage (0..=1).
    pub foam: f32,
    /// Deep foam coverage (0..=1).
    pub deep_foam: f32,
}

/// The simulated grid of one water body.
#[derive(Clone, Debug, PartialEq)]
pub struct InteractionField {
    settings: InteractionSettings,
    ripple: Vec<f32>,
    velocity: Vec<f32>,
    /// Per sample `(height, foam, deep foam, 0)`, the texels the GPU reads.
    texels: Vec<[f32; 4]>,
    time: f64,
    revision: u64,
}

impl InteractionField {
    /// A calm field with the deformers in place.
    ///
    /// # Errors
    ///
    /// The errors of [`InteractionSettings::validate`].
    pub fn new(settings: InteractionSettings) -> Result<Self> {
        settings.validate()?;
        let count = (settings.resolution * settings.resolution) as usize;
        let mut field = Self {
            settings,
            ripple: vec![0.0; count],
            velocity: vec![0.0; count],
            texels: vec![[0.0; 4]; count],
            time: 0.0,
            revision: 0,
        };
        field.compose();
        Ok(field)
    }

    /// The settings the field was built from.
    #[must_use]
    pub fn settings(&self) -> &InteractionSettings {
        &self.settings
    }

    /// Stops the placed foam sources; the foam already there keeps fading.
    pub fn stop_sources(&mut self) {
        self.settings.foam_sources.clear();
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

    fn cell(&self) -> Vec2 {
        Vec2::from(self.settings.size) / self.settings.resolution as f32
    }

    fn corner(&self) -> Vec2 {
        Vec2::from(self.settings.center) - Vec2::from(self.settings.size) * 0.5
    }

    fn position(&self, index: usize) -> Vec2 {
        let n = self.settings.resolution as usize;
        let at = Vec2::new((index % n) as f32, (index / n) as f32);
        self.corner() + (at + Vec2::splat(0.5)) * self.cell()
    }

    /// Calls `change` with every sample within `radius` of `p` and its smooth weight.
    fn each_near(&mut self, p: Vec2, radius: f32, mut change: impl FnMut(&mut Self, usize, f32)) {
        let n = self.settings.resolution as i32;
        let radius = radius.max(self.cell().max_element());
        let lo = ((p - Vec2::splat(radius) - self.corner()) / self.cell()).floor();
        let hi = ((p + Vec2::splat(radius) - self.corner()) / self.cell()).ceil();
        for z in (lo.y as i32).max(0)..(hi.y as i32 + 1).min(n) {
            for x in (lo.x as i32).max(0)..(hi.x as i32 + 1).min(n) {
                let index = (z * n + x) as usize;
                let r = self.position(index).distance(p) / radius;
                if r < 1.0 {
                    let c = (r * std::f32::consts::FRAC_PI_2).cos();
                    change(self, index, c * c);
                }
            }
        }
    }

    /// Raises (or with a negative `amount` lowers) the ripple surface around `p`.
    pub fn disturb(&mut self, p: Vec2, radius: f32, amount: f32) {
        if p.is_finite() && radius.is_finite() && amount.is_finite() {
            self.each_near(p, radius, |field, i, w| field.ripple[i] += amount * w);
        }
    }

    /// A body of `radius` at `p` moving with horizontal `velocity` for `dt` seconds: it
    /// pushes water up ahead of itself and leaves a hollow behind, which the wave equation
    /// spreads into ripples and a wake.
    pub fn move_body(&mut self, p: Vec2, velocity: Vec2, radius: f32, dt: f32) {
        let speed = velocity.length();
        if !(speed.is_finite() && speed > 0.05) {
            return;
        }
        let ahead = velocity / speed * radius * 0.5;
        let amount = self.settings.body_strength * speed.min(20.0) * dt;
        self.disturb(p + ahead, radius, amount);
        self.disturb(p - ahead, radius, -amount);
    }

    /// Advances ripples and foam by `dt` seconds. `breaking` is how strongly the wave at a
    /// position is breaking (0..=1), read only when `breaking_foam` is set.
    pub fn step(&mut self, dt: f32, breaking: impl Fn(Vec2) -> f32) {
        if !(dt.is_finite() && dt > 0.0) {
            return;
        }
        let dt = dt.min(0.25);
        self.step_ripples(dt);
        self.step_foam(dt, breaking);
        self.time += f64::from(dt);
        self.compose();
    }

    fn step_ripples(&mut self, dt: f32) {
        let n = self.settings.resolution as usize;
        let cell = self.cell();
        let speed = self.settings.wave_speed;
        let steps = (speed * dt / (COURANT * cell.min_element()))
            .ceil()
            .max(1.0) as u32;
        let h = dt / steps as f32;
        let decay = (-self.settings.damping * h).exp();
        let inverse = Vec2::ONE / (cell * cell);
        for _ in 0..steps {
            for z in 0..n {
                for x in 0..n {
                    let i = z * n + x;
                    // Outside the grid the neighbour is the sample itself: waves reflect.
                    let here = self.ripple[i];
                    let left = if x > 0 { self.ripple[i - 1] } else { here };
                    let right = if x + 1 < n { self.ripple[i + 1] } else { here };
                    let near = if z > 0 { self.ripple[i - n] } else { here };
                    let far = if z + 1 < n { self.ripple[i + n] } else { here };
                    let laplacian = (left + right - 2.0 * here) * inverse.x
                        + (near + far - 2.0 * here) * inverse.y;
                    self.velocity[i] = (self.velocity[i] + speed * speed * laplacian * h) * decay;
                }
            }
            for (height, velocity) in self.ripple.iter_mut().zip(&self.velocity) {
                *height += velocity * h;
            }
        }
    }

    fn step_foam(&mut self, dt: f32, breaking: impl Fn(Vec2) -> f32) {
        let surface = (-dt / self.settings.foam_seconds).exp();
        let deep = (-dt / self.settings.deep_foam_seconds).exp();
        for texel in &mut self.texels {
            texel[1] *= surface;
            texel[2] *= deep;
        }
        for source in self.settings.foam_sources.clone() {
            self.each_near(Vec2::from(source.center), source.radius, |field, i, w| {
                let added = source.rate * dt * w;
                let texel = &mut field.texels[i];
                texel[1] = (texel[1] + added * (1.0 - source.deep)).min(1.0);
                texel[2] = (texel[2] + added * source.deep).min(1.0);
            });
        }
        if self.settings.breaking_foam > 0.0 {
            for i in 0..self.texels.len() {
                let added =
                    breaking(self.position(i)).clamp(0.0, 1.0) * self.settings.breaking_foam * dt;
                let texel = &mut self.texels[i];
                texel[1] = (texel[1] + added).min(1.0);
                texel[2] = (texel[2] + added * 0.5).min(1.0);
            }
        }
    }

    /// Writes the heights (ripples plus deformers) into the texels.
    fn compose(&mut self) {
        for i in 0..self.texels.len() {
            let p = self.position(i);
            let deformed: f32 = self
                .settings
                .deformers
                .iter()
                .map(|d| d.height(p, self.time))
                .sum();
            self.texels[i][0] = self.ripple[i] + deformed;
        }
        self.revision += 1;
    }

    /// Bilinear sample at water-local `p`; nothing outside the grid. `water.wgsl`
    /// (`field_sample`) computes the same.
    #[must_use]
    pub fn sample(&self, p: Vec2) -> InteractionSample {
        let n = self.settings.resolution as usize;
        let at = (p - self.corner()) / self.cell();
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
        let cell = self.cell();
        let h = |d: Vec2| self.sample(p + d).height;
        Vec2::new(
            (h(Vec2::new(cell.x, 0.0)) - h(Vec2::new(-cell.x, 0.0))) / (2.0 * cell.x),
            (h(Vec2::new(0.0, cell.y)) - h(Vec2::new(0.0, -cell.y))) / (2.0 * cell.y),
        )
    }
}

#[cfg(test)]
mod tests;
