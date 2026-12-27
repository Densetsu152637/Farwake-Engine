//! Authored progressive camera settings and the actual outcome of a frame.
use crate::{Error, Result};
use serde::{Deserialize, Serialize};

/// Camera resolution relative to the viewport.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PathQuality {
    /// One quarter of each dimension.
    Preview,
    /// Half of each dimension.
    #[default]
    Balanced,
    /// One ray per output pixel.
    Native,
}

/// A present setting requests path tracing. Omission selects raster rendering.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PathTracing3D {
    /// Per-axis resolution preset.
    pub quality: PathQuality,
    /// Stationary samples per pixel in 1..=64.
    pub samples: u32,
    /// Secondary rays per path in 0..=8.
    pub max_bounces: u32,
}

impl Default for PathTracing3D {
    fn default() -> Self {
        Self {
            quality: PathQuality::Balanced,
            samples: 8,
            max_bounces: 3,
        }
    }
}

impl PathTracing3D {
    /// Validate authored work limits before any renderer allocation.
    ///
    /// # Errors
    /// Returns `camera3d.path_tracing.invalid` for out-of-range counts.
    pub fn validate(self) -> Result<()> {
        if !(1..=64).contains(&self.samples) || self.max_bounces > 8 {
            return Err(Error::new(
                "camera3d.path_tracing.invalid",
                "Path tracing requires 1..64 samples and 0..8 secondary bounces",
            ));
        }
        Ok(())
    }

    /// Resolve the preset to whole pixels, rounding up.
    ///
    /// # Errors
    /// Rejects empty viewports, invalid counts and more than 4,194,304 paths per frame.
    pub fn resolution(self, viewport: [u32; 2]) -> Result<[u32; 2]> {
        self.validate()?;
        let divisor = match self.quality {
            PathQuality::Preview => 4,
            PathQuality::Balanced => 2,
            PathQuality::Native => 1,
        };
        let size = viewport.map(|x| x.div_ceil(divisor));
        if size.contains(&0) || u64::from(size[0]) * u64::from(size[1]) > 4_194_304 {
            return Err(Error::new(
                "camera3d.path_tracing.size",
                "Path tracing requires 1..4194304 pixels. Choose a lower quality or smaller viewport.",
            ));
        }
        Ok(size)
    }
}

/// Last outcome for a camera that requested progressive rendering.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PathTracingStatus {
    /// Active sample resolution, or zero for raster fallback.
    pub resolution: [u32; 2],
    /// Samples actually accumulated per pixel.
    pub samples: u32,
    /// Requested stopping point.
    pub target_samples: u32,
    /// Present when this frame used the raster path.
    pub fallback_reason: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn path_limits_and_legacy_camera() {
        let camera: super::super::Camera3D = serde_json::from_str("{}").unwrap();
        assert!(camera.path_tracing.is_none());
        assert!(
            serde_json::to_value(camera)
                .unwrap()
                .get("path_tracing")
                .is_none()
        );
        let settings = PathTracing3D::default();
        assert_eq!(settings.resolution([3, 7]).unwrap(), [2, 4]);
        assert!(settings.resolution([4096, 4096]).is_ok());
        assert!(settings.resolution([4097, 4096]).is_err());
        assert!(settings.resolution([0, 1]).is_err());
        for bad in [
            PathTracing3D {
                samples: 0,
                ..settings
            },
            PathTracing3D {
                samples: 65,
                ..settings
            },
            PathTracing3D {
                max_bounces: 9,
                ..settings
            },
        ] {
            assert!(bad.validate().is_err());
        }
    }
}
