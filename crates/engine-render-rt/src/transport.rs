//! Opt-in full scene transport. See docs/rendering-scene-paths.md.

mod upload;

use crate::error::invalid;
use crate::{PathTracer, PathTracerParams, RtDevice, RtError, RtScene, wgsl};

/// Maximum number of secondary rays per path.
pub const MAX_BOUNCES: u32 = 16;
/// Maximum number of analytic lights sampled for direct illumination.
pub const MAX_LIGHTS: usize = 32;

/// Repeating nearest-filtered base colour map and per-mesh vertex coordinates.
#[derive(Clone, Copy, Debug)]
pub struct PathTexture<'a> {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Row-major sRGB colour and linear alpha, four bytes per pixel.
    pub rgba8: &'a [u8],
    /// Coordinates indexed in the original BLAS mesh's local vertex order.
    pub uvs: &'a [[f32; 2]],
}

/// Indexed by [`crate::RtInstanceDesc::material_index`]. Use separate records
/// when instances of a mesh have different UVs or surface properties.
#[derive(Clone, Copy, Debug)]
pub struct PathMaterial<'a> {
    /// Linear RGBA multiplier, each component in 0..=1.
    pub base_color: [f32; 4],
    /// Linear radiance, independent of the base colour.
    pub emission: [f32; 3],
    /// Metal fraction in 0..=1.
    pub metallic: f32,
    /// Perceptual roughness in 0..=1. Zero gives a mirror for metals.
    pub roughness: f32,
    /// Fraction of the surface covered by smooth glass, in 0..=1.
    pub transmission: f32,
    /// Glass index of refraction in 1..=3, relative to air.
    pub ior: f32,
    /// Reject hits with combined alpha below this value in 0..=1.
    pub alpha_cutoff: f32,
    /// Optional base colour map.
    pub texture: Option<PathTexture<'a>>,
}

impl Default for PathMaterial<'_> {
    fn default() -> Self {
        Self {
            base_color: [1.; 4],
            emission: [0.; 3],
            metallic: 0.,
            roughness: 1.,
            transmission: 0.,
            ior: 1.5,
            alpha_cutoff: 0.,
            texture: None,
        }
    }
}

/// Analytic light in world space. Directions follow the emitted rays.
/// Point and spot intensities use inverse-square falloff with a smooth range cutoff.
#[derive(Clone, Copy, Debug)]
pub enum PathLight {
    /// Infinite light with parallel rays.
    Directional {
        /// Nonzero light direction.
        direction: [f32; 3],
        /// Linear RGB irradiance at normal incidence.
        irradiance: [f32; 3],
    },
    /// Isotropic emitter.
    Point {
        /// Emitter position.
        position: [f32; 3],
        /// Positive maximum reach in world units.
        range: f32,
        /// Linear RGB intensity.
        intensity: [f32; 3],
    },
    /// Cone emitter with a smooth transition between cone boundaries.
    Spot {
        /// Emitter position.
        position: [f32; 3],
        /// Positive maximum reach in world units.
        range: f32,
        /// Nonzero cone axis.
        direction: [f32; 3],
        /// Cosine of the inner half angle, greater than outer_cos.
        inner_cos: f32,
        /// Cosine of the outer half angle.
        outer_cos: f32,
        /// Linear RGB intensity on the axis.
        intensity: [f32; 3],
    },
}

pub(crate) fn source() -> String {
    wgsl::path_source(concat!(
        include_str!("shaders/path_surface.wgsl"),
        "\n",
        include_str!("shaders/path_lighting.wgsl"),
        "\n",
        include_str!("shaders/path_transport.wgsl"),
    ))
}

/// One progressive Rgba32Float running mean per camera. Create only when enabled.
#[must_use]
pub struct ScenePathTracer(PathTracer);

impl ScenePathTracer {
    /// Creates an empty accumulator and uploads the shading tables once.
    ///
    /// # Errors
    /// Returns a device error or rejects invalid sizes, materials, lights or budgets.
    pub fn new(
        rt: &RtDevice,
        width: u32,
        height: u32,
        materials: &[PathMaterial<'_>],
        lights: &[PathLight],
    ) -> Result<Self, RtError> {
        // Two 16-byte texels per pixel, at most 512 MiB total.
        if u64::from(width) * u64::from(height) > 16 * 1024 * 1024 {
            return Err(invalid("scene path accumulation exceeds 16 Mi pixels"));
        }
        PathTracer::create(rt, width, height, source, |device| {
            upload::tables(device, materials, lights)
        })
        .map(Self)
    }

    /// Checks what [`Self::new`] and [`Self::set_shading`] would reject in the
    /// shading inputs, without creating or uploading anything.
    ///
    /// # Errors
    /// Rejects invalid materials, lights, textures, UVs or table budgets.
    pub fn check(
        limits: &wgpu::Limits,
        materials: &[PathMaterial<'_>],
        lights: &[PathLight],
    ) -> Result<(), RtError> {
        upload::check(limits, materials, lights)
    }

    /// Replaces shading data without rebuilding the pipeline or textures.
    ///
    /// # Errors
    /// Rejects invalid inputs or an unavailable device and preserves the old data.
    pub fn set_shading(
        &mut self,
        materials: &[PathMaterial<'_>],
        lights: &[PathLight],
    ) -> Result<(), RtError> {
        self.0
            .replace_tables(|device| upload::tables(device, materials, lights))
    }

    /// Records one sample per pixel including direct illumination at depth zero.
    /// Reset after camera, geometry or parameter changes.
    ///
    /// # Errors
    /// As [`PathTracer::record_frame`]. Also rejects more than [`MAX_BOUNCES`]
    /// continuations or a frame count that cannot be represented exactly as f32.
    pub fn record_frame(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        scene: &RtScene,
        params: &PathTracerParams,
    ) -> Result<(), RtError> {
        if params.max_bounces > MAX_BOUNCES || self.frame_count() >= 1 << 24 {
            return Err(invalid("scene path bounce or sample budget exceeded"));
        }
        self.0.record_frame(encoder, scene, params)
    }

    /// Restart the sample sequence on the next recorded frame.
    pub fn reset(&mut self) {
        self.0.reset()
    }
    /// Samples accumulated per pixel.
    pub fn frame_count(&self) -> u32 {
        self.0.frame_count()
    }
    /// Width and height in pixels.
    pub fn size(&self) -> (u32, u32) {
        self.0.size()
    }
    /// Current running mean, with sample count in alpha.
    pub fn output(&self) -> &wgpu::Texture {
        self.0.output()
    }
    /// View of the current ping-pong output, changing after every frame.
    pub fn output_view(&self) -> &wgpu::TextureView {
        self.0.output_view()
    }
    /// Blocking readback of the cumulative number of discarded samples.
    ///
    /// # Errors
    /// Returns a device or readback error on failure.
    pub fn read_non_finite_samples(&self) -> Result<u32, RtError> {
        self.0.read_non_finite_samples()
    }
}
