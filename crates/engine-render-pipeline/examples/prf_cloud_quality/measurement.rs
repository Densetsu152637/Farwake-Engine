//! Cloud benchmark options, device limits and per-path measurements.

use engine_render_pipeline::{BoxResult, HdrImage};

/// A quarter-resolution history needs 16 frames before sampling.
pub(super) const WARM_UP: u32 = 16;
/// At most 32 KiB of f64 timings per camera and downscale.
const MAX_FRAMES: u32 = 4096;

/// What one run measures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub size: [u32; 2],
    pub frames: u32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            size: [3840, 2160],
            frames: 32,
        }
    }
}

impl Options {
    /// The options of the command line after the program name.
    pub fn parse(args: &[&str]) -> BoxResult<Self> {
        let mut options = Self::default();
        let mut rest = args.iter();
        while let Some(&name) = rest.next() {
            let value: u32 = rest
                .next()
                .ok_or_else(|| format!("{name} needs a value"))?
                .parse()?;
            if value == 0 {
                return Err(format!("{name} must be at least 1").into());
            }
            match name {
                "--width" => options.size[0] = value,
                "--height" => options.size[1] = value,
                "--frames" => options.frames = value,
                _ => return Err(format!("unknown argument {name}").into()),
            }
        }
        options.frame_end()?;
        Ok(options)
    }

    /// Exclusive frame index after warm-up and all requested samples.
    pub(super) fn frame_end(self) -> BoxResult<u32> {
        if !(1..=MAX_FRAMES).contains(&self.frames) {
            return Err(format!("--frames must be between 1 and {MAX_FRAMES}").into());
        }
        self.frames
            .checked_add(WARM_UP)
            .ok_or_else(|| "cloud frame count overflow".into())
    }
}

/// One scene, camera motion and downscale.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub scene: &'static str,
    pub moving: bool,
    pub downscale: u32,
    /// Median GPU time of the cloud passes; `None` without `TIMESTAMP_QUERY`.
    pub pass_ms: Option<f64>,
    /// Mean absolute luminance difference from full resolution (linear HDR).
    pub mean_difference: f64,
    /// Largest absolute luminance difference from full resolution.
    pub max_difference: f64,
}

impl Row {
    /// Format one valid measurement as a JSON line.
    pub fn json(&self) -> String {
        let time = self
            .pass_ms
            .map_or_else(|| "null".into(), |ms| format!("{ms:.4}"));
        format!(
            r#"{{"scene":"{}","camera":"{}","downscale":{},"pass_ms":{time},"mean_difference":{:.6},"max_difference":{:.6}}}"#,
            self.scene,
            if self.moving { "moving" } else { "still" },
            self.downscale,
            self.mean_difference,
            self.max_difference,
        )
    }
}

/// Check output and HDR readback sizes before allocating any render targets.
pub(super) fn validate_size(size: [u32; 2], limits: &wgpu::Limits) -> BoxResult<()> {
    let limit = limits.max_texture_dimension_2d;
    if size.iter().any(|n| !(1..=limit).contains(n)) {
        return Err(
            format!("width and height must be between 1 and {limit} on this device").into(),
        );
    }

    // read_rgba16f copies eight bytes per texel into aligned GPU buffer rows.
    let [width, height] = size;
    let alignment = u64::from(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let row = (u64::from(width) * 8).next_multiple_of(alignment);
    if width.checked_mul(height).is_none()
        || row > u64::from(u32::MAX)
        || row
            .checked_mul(u64::from(height))
            .is_none_or(|bytes| bytes > limits.max_buffer_size)
    {
        return Err("HDR readback exceeds the device buffer limit".into());
    }
    Ok(())
}

/// Only adapters without timestamp queries may omit the timing.
pub(super) fn median_time(times: &mut [f64], expected: Option<usize>) -> BoxResult<Option<f64>> {
    let Some(expected) = expected else {
        return Ok(None);
    };
    if times.is_empty() || times.len() != expected {
        return Err(format!("expected {expected} cloud timings, got {}", times.len()).into());
    }
    if times.iter().any(|ms| !ms.is_finite() || *ms <= 0.0) {
        return Err("cloud timings must be finite and positive".into());
    }
    times.sort_unstable_by(f64::total_cmp);
    let lower = times[(times.len() - 1) / 2];
    let upper = times[times.len() / 2];
    Ok(Some(lower.midpoint(upper)))
}

/// Mean and largest absolute luminance difference of two images of one size.
pub(super) fn difference(a: &HdrImage, b: &HdrImage) -> BoxResult<(f64, f64)> {
    if a.size != b.size || a.pixels.is_empty() {
        return Err("images of different or zero size".into());
    }
    let luma = |p: &[f32; 4]| {
        0.2126 * f64::from(p[0]) + 0.7152 * f64::from(p[1]) + 0.0722 * f64::from(p[2])
    };
    let mut sum = 0.0;
    let mut largest = 0.0f64;
    for (index, (p, q)) in a.pixels.iter().zip(&b.pixels).enumerate() {
        let difference = (luma(p) - luma(q)).abs();
        if !difference.is_finite() {
            return Err(format!("nonfinite cloud luminance difference at pixel {index}").into());
        }
        sum += difference;
        largest = largest.max(difference);
    }
    Ok((sum / a.pixels.len() as f64, largest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_difference_rejects_nonfinite_rgb_in_either_image() {
        let reference = HdrImage {
            size: [2, 1],
            pixels: vec![[0.0, 0.0, 0.0, 1.0]; 2],
        };
        let mut image = reference.clone();
        image.pixels[0][0] = 2.0;
        assert_eq!(difference(&image, &reference).unwrap(), (0.2126, 0.4252));
        assert_eq!(difference(&reference, &image).unwrap(), (0.2126, 0.4252));
        for channel in 0..3 {
            for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let mut invalid = image.clone();
                invalid.pixels[1][channel] = value;
                assert!(difference(&invalid, &reference).is_err());
                assert!(difference(&reference, &invalid).is_err());
            }
        }
    }

    #[test]
    fn cloud_target_and_padded_readback_must_fit_the_device() {
        let limits = wgpu::Limits {
            max_texture_dimension_2d: 64,
            max_buffer_size: 64 * 64 * 8,
            ..Default::default()
        };
        assert!(validate_size([64, 64], &limits).is_ok());
        for size in [[65, 1], [1, 65], [0, 1], [1, 0]] {
            assert!(validate_size(size, &limits).is_err(), "accepted {size:?}");
        }
        let small_buffer = wgpu::Limits {
            max_buffer_size: 512,
            ..limits
        };
        assert!(validate_size([1, 2], &small_buffer).is_ok());
        assert!(validate_size([1, 3], &small_buffer).is_err());
    }

    #[test]
    fn timestamp_support_requires_a_complete_finite_series() {
        assert_eq!(median_time(&mut [], None).unwrap(), None);
        assert!(median_time(&mut [], Some(1)).is_err());
        assert!(median_time(&mut [1.0], Some(2)).is_err());
        assert!(median_time(&mut [f64::NAN], Some(1)).is_err());
        assert!(median_time(&mut [0.0], Some(1)).is_err());
        assert_eq!(median_time(&mut [3.0, 1.0], Some(2)).unwrap(), Some(2.0));
        assert_eq!(
            median_time(&mut [1.0, 4.0, 2.0], Some(3)).unwrap(),
            Some(2.0)
        );
    }
}
