//! Local interaction with the water on a bounded grid: ripples and wakes (a damped
//! shallow-water wave equation with reflecting edges), authored shape and texture deformers,
//! and persistent surface and deep foam. Heights are added to the water body's surface, on
//! the CPU for queries and buoyancy and, from the same samples, on the GPU.
//!
//! The field is deterministic: the same settings and the same calls give the same values.
use crate::{Error, Result};
use glam::Vec2;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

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
/// Time advanced by one call, including the corresponding body displacement.
const MAX_STEP_SECONDS: f32 = 0.25;

mod deformer;
mod frame;
pub use deformer::{Deformer, DeformerShape, DeformerTexture};
pub use frame::InteractionFrame;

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
        for deformer in &self.deformers {
            deformer.validate()?;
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

impl InteractionSettings {
    fn cell(&self) -> Vec2 {
        Vec2::from(self.size) / self.resolution as f32
    }

    fn corner(&self) -> Vec2 {
        Vec2::from(self.center) - Vec2::from(self.size) * 0.5
    }

    fn position(&self, index: usize) -> Vec2 {
        let n = self.resolution as usize;
        let at = Vec2::new((index % n) as f32, (index / n) as f32);
        self.corner() + (at + Vec2::splat(0.5)) * self.cell()
    }

    /// Calls `change` with every sample within `radius` of `p` and its smooth weight.
    fn each_near(&self, p: Vec2, radius: f32, mut change: impl FnMut(usize, f32)) {
        let n = self.resolution as i32;
        let radius = radius.max(self.cell().max_element());
        let lo = ((p - Vec2::splat(radius) - self.corner()) / self.cell()).floor();
        let hi = ((p + Vec2::splat(radius) - self.corner()) / self.cell()).ceil();
        // An ocean accepts arbitrarily distant finite points. Clamp before the
        // inclusive upper bound is converted to an exclusive integer endpoint.
        let end = |v: f32| (v as i32).clamp(-1, n - 1) + 1;
        for z in (lo.y as i32).max(0)..end(hi.y) {
            for x in (lo.x as i32).max(0)..end(hi.x) {
                let index = (z * n + x) as usize;
                let r = self.position(index).distance(p) / radius;
                if r < 1.0 {
                    let c = (r * std::f32::consts::FRAC_PI_2).cos();
                    change(index, c * c);
                }
            }
        }
    }

    fn wake_weight(&self, center: Vec2, radius: f32) -> f64 {
        let mut total = 0.0;
        if center.is_finite() {
            self.each_near(center, radius, |_, weight| total += f64::from(weight));
        }
        total
    }
}

/// The simulated grid of one water body. Only the completed frame is shared
/// with readers. The live ripple and velocity arrays remain private.
#[derive(Clone, Debug)]
pub struct InteractionField {
    frame: Arc<InteractionFrame>,
    spare: Option<Arc<InteractionFrame>>,
    ripple: Vec<f32>,
    velocity: Vec<f32>,
    time: f64,
}

impl PartialEq for InteractionField {
    fn eq(&self, other: &Self) -> bool {
        // A render buffer retained for reuse has no effect on simulation state.
        self.frame == other.frame
            && self.ripple == other.ripple
            && self.velocity == other.velocity
            && self.time == other.time
    }
}

impl InteractionField {
    /// A calm field with the deformers in place.
    ///
    /// # Errors
    ///
    /// The errors of [`InteractionSettings::validate`].
    pub fn new(settings: InteractionSettings) -> Result<Self> {
        settings.validate()?;
        let count = settings.resolution.pow(2) as usize;
        let mut field = Self {
            frame: Arc::new(InteractionFrame::new(Arc::new(settings))),
            spare: None,
            ripple: vec![0.0; count],
            velocity: vec![0.0; count],
            time: 0.0,
        };
        field.compose();
        Ok(field)
    }

    /// Shares the most recently composed samples until all readers release them.
    #[must_use]
    pub fn frame(&self) -> Arc<InteractionFrame> {
        self.frame.clone()
    }

    /// The settings the field was built from.
    #[must_use]
    pub fn settings(&self) -> &InteractionSettings {
        self.frame.settings()
    }

    /// Stops the placed foam sources. Existing foam keeps fading.
    pub fn stop_sources(&mut self) {
        let frame = Arc::make_mut(&mut self.frame);
        Arc::make_mut(&mut frame.settings).foam_sources.clear();
    }

    /// The current frame's row-major samples.
    #[must_use]
    pub fn texels(&self) -> &[[f32; 4]] {
        self.frame.texels()
    }

    /// Changes whenever the samples do.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.frame.revision()
    }

    /// Bilinear sample at water-local `p`, zero outside the grid.
    #[must_use]
    pub fn sample(&self, p: Vec2) -> InteractionSample {
        self.frame.sample(p)
    }

    /// The slope `(dh/dx, dh/dz)` of the added height at `p`.
    #[must_use]
    pub fn slope(&self, p: Vec2) -> Vec2 {
        self.frame.slope(p)
    }

    /// Raises (or with a negative `amount` lowers) the ripple surface around `p`.
    /// Samples and render texels include the change after the next [`Self::step`].
    pub fn disturb(&mut self, p: Vec2, radius: f32, amount: f32) {
        if p.is_finite() && radius.is_finite() && amount.is_finite() {
            self.frame
                .settings
                .each_near(p, radius, |i, w| self.ripple[i] += amount * w);
        }
    }

    /// A body of `radius` at `p` moving with horizontal `velocity` for `dt` seconds: it
    /// pushes water up ahead of itself and leaves a hollow behind, which the wave equation
    /// spreads into ripples and a wake. The bow and stern displace equal volumes
    /// even at a grid edge. If either covers no samples, there is no transfer.
    /// Travel is limited to 20 m/s over the same maximum 0.25 s interval as [`Self::step`].
    pub fn move_body(&mut self, p: Vec2, velocity: Vec2, radius: f32, dt: f32) {
        let speed = velocity.length();
        if !(speed.is_finite() && speed > 0.05 && dt.is_finite() && dt > 0.0) {
            return;
        }
        let settings = &self.frame.settings;
        let direction = velocity / speed;
        let ahead = direction * radius * 0.5;
        let amount = settings.body_strength * speed.min(20.0) * dt.min(MAX_STEP_SECONDS);
        if amount == 0.0 {
            return;
        }

        // Clipping and subcell offsets can leave unequal sampled weights. Limit
        // the transfer to the smaller footprint so neither lobe is amplified.
        // Sum in f64 and revisit just these cells instead of storing a grid.
        let (bow, stern) = (p + ahead, p - ahead);
        let bow_weight = settings.wake_weight(bow, radius);
        let stern_weight = settings.wake_weight(stern, radius);
        let transfer = f64::from(amount) * bow_weight.min(stern_weight);
        if transfer == 0.0 {
            return;
        }

        // A translating height profile h has vertical velocity -u·grad(h).
        // Starting it at rest sends equal waves forward and backward. Limit
        // transport to the wave speed so it obeys the same Courant bound.
        let transport = direction * speed.min(settings.wave_speed) / (2.0 * settings.cell());
        let n = settings.resolution as usize;
        for (center, height) in [
            (bow, transfer / bow_weight),
            (stern, -transfer / stern_weight),
        ] {
            settings.each_near(center, radius, |i, weight| {
                let displacement = (height * f64::from(weight)) as f32;
                self.ripple[i] += displacement;
                add_wake_flux(&mut self.velocity, n, i, transport * displacement);
            });
        }
    }

    /// Advances ripples and foam by `dt` seconds. `breaking` is how strongly the wave at a
    /// position is breaking (0..=1), read only when `breaking_foam` is set.
    pub fn step(&mut self, dt: f32, breaking: impl Fn(Vec2) -> f32) {
        if !(dt.is_finite() && dt > 0.0) {
            return;
        }
        let dt = dt.min(MAX_STEP_SECONDS);
        self.step_ripples(dt);
        self.advance_foam(dt);
        Arc::make_mut(&mut self.frame).add_foam(dt, breaking);
        self.time += f64::from(dt);
        self.compose();
    }

    fn step_ripples(&mut self, dt: f32) {
        let n = self.frame.settings.resolution as usize;
        let cell = self.frame.settings.cell();
        let speed = self.frame.settings.wave_speed;
        let steps = (speed * dt / (COURANT * cell.min_element()))
            .ceil()
            .max(1.0) as u32;
        let h = dt / steps as f32;
        let decay = (-self.frame.settings.damping * h).exp();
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

    fn advance_foam(&mut self, dt: f32) {
        let surface = (-dt / self.frame.settings.foam_seconds).exp();
        let deep = (-dt / self.frame.settings.deep_foam_seconds).exp();
        if let Some(current) = Arc::get_mut(&mut self.frame) {
            for texel in &mut current.texels {
                texel[1] *= surface;
                texel[2] *= deep;
            }
            return;
        }

        // A renderer still owns the current samples. Recycle the previous buffer
        // once released. Only decayed foam carries over, heights are recomputed.
        let mut next = self
            .spare
            .take()
            .filter(|frame| Arc::strong_count(frame) == 1)
            .unwrap_or_else(|| Arc::new(InteractionFrame::new(self.frame.settings.clone())));
        let output = Arc::make_mut(&mut next);
        output.settings = self.frame.settings.clone();
        output.revision = self.frame.revision;
        for (new, old) in output.texels.iter_mut().zip(&self.frame.texels) {
            new[1] = old[1] * surface;
            new[2] = old[2] * deep;
        }
        self.spare = Some(std::mem::replace(&mut self.frame, next));
    }

    /// Writes the heights (ripples plus deformers) into the texels.
    fn compose(&mut self) {
        let frame = Arc::make_mut(&mut self.frame);
        for (i, texel) in frame.texels.iter_mut().enumerate() {
            let p = frame.settings.position(i);
            let deformed: f32 = frame
                .settings
                .deformers
                .iter()
                .map(|d| d.height_validated(p, self.time))
                .sum();
            texel[0] = self.ripple[i] + deformed;
        }
        frame.revision += 1;
    }
}

// Scatter the centred derivative to the same neighbours as the wave stencil.
// At a wall, keep the missing neighbour's share in this cell. Each pair then
// sums to zero even when the body overlaps the edge of the grid.
fn add_wake_flux(velocity: &mut [f32], n: usize, i: usize, flux: Vec2) {
    let mut transfer = |coordinate: usize, stride: usize, amount: f32| {
        let back = if coordinate == 0 { i } else { i - stride };
        let front = if coordinate + 1 == n { i } else { i + stride };
        velocity[back] -= amount;
        velocity[front] += amount;
    };
    transfer(i % n, 1, flux.x);
    transfer(i / n, n, flux.y);
}

#[cfg(test)]
mod tests;
