//! One per-view HDR + depth snapshot. Keep both planes in the last default
//! fragment storage slot so indirect materials need no more texture bindings.
use super::{GlassQuality, MeshViewState, SceneMesh};
use crate::targets::FrameTargets;
use engine_render_wgpu::GpuContext;

const CAP: u64 = 128 * 1024 * 1024;
const EMPTY: u64 = 4;

pub(crate) fn supported(limits: &wgpu::Limits) -> bool {
    limits.max_storage_buffers_per_shader_stage >= 8
}

pub(crate) fn layout(
    device: &wgpu::Device,
    base: &[wgpu::BindGroupLayoutEntry],
) -> Vec<wgpu::BindGroupLayoutEntry> {
    let mut entries = base.to_vec();
    if supported(&device.limits()) {
        entries.push(wgpu::BindGroupLayoutEntry {
            binding: 3,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(EMPTY),
            },
            count: None,
        });
    }
    entries
}

// GPU texture copies require 256-byte row alignment. WGSL computes the
// same pitches in u32 words. The two planes share a single binding.
fn pitches(width: u32) -> [u32; 2] {
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    [8, 4].map(|bpp| (width * bpp).div_ceil(align) * align)
}

fn snapshot_bytes([width, height]: [u32; 2], limits: &wgpu::Limits) -> u64 {
    let [color, depth] = pitches(width);
    let bytes = (u64::from(color) + u64::from(depth)) * u64::from(height);
    if bytes > 0
        && bytes
            <= CAP
                .min(limits.max_buffer_size)
                .min(limits.max_storage_buffer_binding_size)
    {
        bytes
    } else {
        EMPTY
    }
}

impl MeshViewState {
    pub(super) fn prepare_glass(
        &mut self,
        gpu: &GpuContext,
        meshes: &[SceneMesh<'_>],
        size: [u32; 2],
        enabled: bool,
    ) {
        let limits = gpu.device.limits();
        if !supported(&limits) {
            return;
        }
        let requested = enabled
            && self.transparent.iter().any(|batch| {
                meshes[batch.source]
                    .params
                    .glass
                    .is_some_and(|g| g.transmission > 0.0 && g.quality == GlassQuality::Refract)
            });
        let bytes = if requested
            && gpu
                .adapter
                .get_downlevel_capabilities()
                .flags
                .contains(wgpu::DownlevelFlags::DEPTH_TEXTURE_AND_BUFFER_COPIES)
        {
            snapshot_bytes(size, &limits)
        } else {
            EMPTY
        };
        if self
            .snapshot
            .as_ref()
            .is_some_and(|buffer| buffer.size() == bytes)
        {
            return;
        }
        // The old parameter group references the previous snapshot.
        self.params = None;
        self.snapshot = Some(gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("opaque HDR and depth for glass"),
            size: bytes,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        }));
    }

    pub(crate) fn capture_glass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        targets: &FrameTargets,
        scene: usize,
    ) {
        let Some(buffer) = self
            .snapshot
            .as_ref()
            .filter(|buffer| buffer.size() > EMPTY)
        else {
            return;
        };
        let [width, height] = targets.render_size;
        let [color, depth] = pitches(width);
        let mut copy = |texture: &wgpu::Texture, aspect, offset, pitch| {
            let mut source = texture.as_image_copy();
            source.aspect = aspect;
            encoder.copy_texture_to_buffer(
                source,
                wgpu::TexelCopyBufferInfo {
                    buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset,
                        bytes_per_row: Some(pitch),
                        rows_per_image: Some(height),
                    },
                },
                texture.size(),
            );
        };
        copy(
            &targets.scene_color(scene).texture,
            wgpu::TextureAspect::All,
            0,
            color,
        );
        copy(
            &targets.depth.texture,
            wgpu::TextureAspect::DepthOnly,
            u64::from(color) * u64::from(height),
            depth,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn glass_budget_accounts_for_padded_rows_and_binding_limits() {
        let mut limits = wgpu::Limits::default();
        assert_eq!(snapshot_bytes([1920, 1080], &limits), 24_883_200);
        assert_eq!(snapshot_bytes([65, 65], &limits), (768 + 512) * 65);
        assert_eq!(snapshot_bytes([7680, 4320], &limits), EMPTY);
        limits.max_storage_buffer_binding_size = 16 * 1024 * 1024;
        assert_eq!(snapshot_bytes([1920, 1080], &limits), EMPTY);
        limits.max_storage_buffers_per_shader_stage = 7;
        assert!(!supported(&limits));
    }
}
