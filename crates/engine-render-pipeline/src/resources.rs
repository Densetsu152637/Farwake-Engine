//! GPU meshes and textures shared by the built-in mesh path and features.

use crate::error::{Context, Result, ensure};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use wgpu::util::DeviceExt;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn next_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

/// A resident nearest-clamp RGBA8 map backed by packed texels. This keeps
/// the indirect path within the 16 sampled-texture limit.
#[derive(Debug)]
pub struct GpuMaterialMap {
    pub(crate) id: u64,
    pub(crate) buffer: wgpu::Buffer,
}

impl GpuMaterialMap {
    /// Upload an immutable asset. The shader selects sRGB RGB or linear red.
    ///
    /// # Errors
    /// Rejects malformed dimensions, unsupported layouts and oversize maps.
    pub fn rgba8(device: &wgpu::Device, size: [u32; 2], pixels: &[u8]) -> Result<Arc<Self>> {
        let limits = device.limits();
        ensure!(
            map_support(&limits),
            "mesh maps require seven storage buffer bindings per fragment stage"
        );
        ensure!(
            size.iter()
                .all(|&v| (1..=limits.max_texture_dimension_2d).contains(&v)),
            "invalid mesh map dimensions"
        );
        let bytes = 4 * u64::from(size[0]) * u64::from(size[1]);
        ensure!(
            bytes == pixels.len() as u64
                && bytes + 8
                    <= limits
                        .max_storage_buffer_binding_size
                        .min(limits.max_buffer_size),
            "invalid or oversized mesh map upload"
        );
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mesh map dimensions and RGBA8"),
            size: bytes + 8,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: true,
        });
        for (offset, data) in [(0, bytemuck::bytes_of(&size)), (8, pixels)] {
            buffer
                .slice(offset..offset + data.len() as u64)
                .get_mapped_range_mut()
                .map_err(|e| crate::Error::Invalid(format!("mesh map upload: {e:?}")))?
                .copy_from_slice(data);
        }
        buffer.unmap();
        Ok(Arc::new(Self {
            id: next_id(),
            buffer,
        }))
    }
}

// Four view buffers, one instance buffer, two maps. No new sampled textures.
pub(crate) fn map_support(limits: &wgpu::Limits) -> bool {
    limits.max_storage_buffers_per_shader_stage >= 7
}

pub(crate) fn map_layout(
    device: &wgpu::Device,
    base: &[wgpu::BindGroupLayoutEntry],
) -> Vec<wgpu::BindGroupLayoutEntry> {
    let mut entries = base.to_vec();
    if map_support(&device.limits()) {
        entries.extend([9, 10].map(|binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(12),
            },
            count: None,
        }));
    }
    entries
}

/// The engine vertex: `engine::mesh`'s `EngineVertex` (48 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct EngineVertex {
    /// Position in mesh space.
    pub position: [f32; 3],
    /// Primary texture coordinates.
    pub uv: [f32; 2],
    /// Vertex colour, RGBA.
    pub color: [f32; 4],
    /// Zero when the mesh has no authored normals.
    pub normal: [f32; 3],
}

const ENGINE_ATTRIBUTES: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
    0 => Float32x3,
    1 => Float32x2,
    2 => Float32x4,
    3 => Float32x3,
];

/// Vertex buffer layout of [`EngineVertex`] at buffer slot 0.
pub const ENGINE_VERTEX_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: std::mem::size_of::<EngineVertex>() as u64,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &ENGINE_ATTRIBUTES,
};

const UV2_ATTRIBUTES: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![4 => Float32x2];

/// Layout of the optional second UV stream at buffer slot 1 (`@location(4)`,
/// 8 bytes per vertex). Only the lightmapped built-in pipelines declare it;
/// every other pipeline ignores the buffer even when a mesh carries one.
pub const ENGINE_UV2_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: std::mem::size_of::<[f32; 2]>() as u64,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &UV2_ATTRIBUTES,
};

/// An uploaded triangle-list mesh. Cheap to share through `Arc`; its `id` is
/// unique for the process and keys instancing batches.
#[derive(Debug)]
pub struct GpuMesh {
    id: u64,
    pub(crate) motion: Option<(crate::motion_history::MotionKey, wgpu::Buffer)>,
    /// The vertex buffer (slot 0).
    pub vertex: wgpu::Buffer,
    /// Optional second UV set (one `[f32; 2]` per vertex) bound at slot 1 and
    /// read only by lightmapped draws.
    pub uv2: Option<wgpu::Buffer>,
    /// `u32` indices, for indexed meshes.
    pub index: Option<wgpu::Buffer>,
    /// Index count when indexed, else vertex count.
    pub count: u32,
    /// Bytes per vertex in the vertex buffer.
    pub vertex_stride: u64,
}

impl GpuMesh {
    /// Upload engine vertices and optional `u32` indices (a triangle list).
    ///
    /// # Errors
    ///
    /// See [`Self::from_bytes`].
    pub fn from_engine_vertices(
        device: &wgpu::Device,
        label: &str,
        vertices: &[EngineVertex],
        indices: &[u32],
    ) -> Result<Arc<Self>> {
        Self::from_bytes(
            device,
            label,
            bytemuck::cast_slice(vertices),
            std::mem::size_of::<EngineVertex>() as u64,
            indices,
        )
    }

    /// Upload engine vertices with a second UV set (`uv2` holds one finite pair
    /// per vertex) and optional `u32` indices (a triangle list).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`](crate::Error::Invalid) if `uv2` does not match the
    /// vertex count or is not finite, and for the failures of [`Self::from_bytes`].
    pub fn from_engine_vertices_with_uv2(
        device: &wgpu::Device,
        label: &str,
        vertices: &[EngineVertex],
        uv2: &[[f32; 2]],
        indices: &[u32],
    ) -> Result<Arc<Self>> {
        ensure!(
            uv2.len() == vertices.len(),
            "second UV set has {} entries for {} vertices",
            uv2.len(),
            vertices.len()
        );
        ensure!(
            uv2.iter().flatten().all(|v| v.is_finite()),
            "second UV set must be finite"
        );
        let mut mesh = Self::from_bytes(
            device,
            label,
            bytemuck::cast_slice(vertices),
            std::mem::size_of::<EngineVertex>() as u64,
            indices,
        )?;
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytemuck::cast_slice(uv2),
            usage: wgpu::BufferUsages::VERTEX,
        });
        Arc::get_mut(&mut mesh)
            .context("a freshly created mesh is uniquely owned")?
            .uv2 = Some(buffer);
        Ok(mesh)
    }

    /// Whether the mesh carries a second UV set (required by lightmapped draws).
    pub fn has_uv2(&self) -> bool {
        self.uv2.is_some()
    }

    /// Upload raw vertex bytes of any layout (`stride` bytes per vertex).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`](crate::Error::Invalid) if `stride` is zero, the
    /// bytes are not a nonzero whole number of vertices, an index is out of range or
    /// the count is not a `u32` number of complete triangles.
    pub fn from_bytes(
        device: &wgpu::Device,
        label: &str,
        vertex_bytes: &[u8],
        stride: u64,
        indices: &[u32],
    ) -> Result<Arc<Self>> {
        ensure!(stride > 0, "vertex stride must be positive");
        ensure!(
            !vertex_bytes.is_empty() && (vertex_bytes.len() as u64).is_multiple_of(stride),
            "mesh vertex data must be a nonzero whole number of vertices"
        );
        let vertices = vertex_bytes.len() as u64 / stride;
        ensure!(
            indices.iter().all(|&i| u64::from(i) < vertices),
            "mesh index exceeds vertex count"
        );
        let count = if indices.is_empty() {
            vertices
        } else {
            indices.len() as u64
        };
        ensure!(
            count.is_multiple_of(3) && count <= u64::from(u32::MAX),
            "meshes are complete triangle lists"
        );
        let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: vertex_bytes,
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index = (!indices.is_empty()).then(|| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytemuck::cast_slice(indices),
                usage: wgpu::BufferUsages::INDEX,
            })
        });
        Ok(Arc::new(Self {
            id: next_id(),
            motion: None,
            vertex,
            uv2: None,
            index,
            count: count as u32,
            vertex_stride: stride,
        }))
    }

    /// Opt into motion history for this draw, sharing the existing GPU buffers.
    /// For custom vertex shaders supply the final local-space positions in an
    /// engine vertex stream with the same vertex order. The motion pass uses the
    /// original indices. Keep the source buffers immutable until history expires.
    ///
    /// # Errors
    /// Rejects incompatible vertex layouts or counts.
    pub fn with_motion(
        &self,
        key: crate::motion_history::MotionKey,
        displaced: Option<&GpuMesh>,
    ) -> Result<Arc<Self>> {
        let pose = displaced.unwrap_or(self);
        ensure!(
            self.vertex_stride == ENGINE_VERTEX_LAYOUT.array_stride
                && pose.vertex_stride == self.vertex_stride
                && pose.vertex.size() == self.vertex.size(),
            "motion requires matching engine vertex streams"
        );
        Ok(Arc::new(Self {
            id: next_id(),
            motion: Some((key, pose.vertex.clone())),
            vertex: self.vertex.clone(),
            uv2: self.uv2.clone(),
            index: self.index.clone(),
            count: self.count,
            vertex_stride: self.vertex_stride,
        }))
    }

    /// Process-unique id of this mesh.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Bind slot 0 and, when present, the second UV set at slot 1. Only
    /// passes that own slot 1 (the built-in mesh path) may call this;
    /// [`GpuMesh::draw`] never touches slot 1, which instancing features use.
    pub fn bind_vertex_buffers(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_vertex_buffer(0, self.vertex.slice(..));
        self.bind_uv2(pass);
    }

    /// Bind the second UV set at slot 1 when the mesh has one.
    pub fn bind_uv2(&self, pass: &mut wgpu::RenderPass<'_>) {
        if let Some(uv2) = &self.uv2 {
            pass.set_vertex_buffer(1, uv2.slice(..));
        }
    }

    /// Bind the buffers at vertex slot 0 and draw `instances`.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, instances: std::ops::Range<u32>) {
        self.draw_vertices(pass, instances, &self.vertex);
    }

    pub(crate) fn draw_vertices(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        instances: std::ops::Range<u32>,
        vertex: &wgpu::Buffer,
    ) {
        pass.set_vertex_buffer(0, vertex.slice(..));
        match &self.index {
            Some(index) => {
                pass.set_index_buffer(index.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..self.count, 0, instances);
            }
            None => pass.draw(0..self.count, instances),
        }
    }
}

/// A sampled texture (RGBA8, or immutable BC7 or BC5 blocks) with a colour view
/// and a linear view (data such as normal and metallic-roughness maps).
#[derive(Debug)]
pub struct GpuTexture {
    id: u64,
    /// The texture.
    pub texture: wgpu::Texture,
    /// sRGB view: colour sampling decodes sRGB (BC5 has none, so it is linear).
    pub view: wgpu::TextureView,
    /// Unorm view of the same texels: data sampling stays linear.
    pub linear_view: wgpu::TextureView,
    /// Width and height in pixels.
    pub size: [u32; 2],
}

/// Usages of every [`GpuTexture`]: sampled, written by uploads and copies,
/// and renderable (stream textures callers draw into).
pub const TEXTURE_USAGES: wgpu::TextureUsages = wgpu::TextureUsages::TEXTURE_BINDING
    .union(wgpu::TextureUsages::COPY_DST)
    .union(wgpu::TextureUsages::COPY_SRC)
    .union(wgpu::TextureUsages::RENDER_ATTACHMENT);

impl GpuTexture {
    /// An empty texture of `size` (contents undefined until written).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`](crate::Error::Invalid) if `size` is zero or exceeds
    /// the device's texture limit.
    pub fn new(device: &wgpu::Device, label: &str, size: [u32; 2]) -> Result<Arc<Self>> {
        ensure!(size[0] > 0 && size[1] > 0, "texture size must be nonzero");
        let max = device.limits().max_texture_dimension_2d;
        ensure!(
            size[0] <= max && size[1] <= max,
            "texture exceeds the device limit of {max}"
        );
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: TEXTURE_USAGES,
            view_formats: &[wgpu::TextureFormat::Rgba8Unorm],
        });
        let view = texture.create_view(&Default::default());
        let linear_view = texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(wgpu::TextureFormat::Rgba8Unorm),
            ..Default::default()
        });
        Ok(Arc::new(Self {
            id: next_id(),
            texture,
            view,
            linear_view,
            size,
        }))
    }

    /// An immutable block-compressed texture with a mip chain: `format` is
    /// `Bc7RgbaUnorm` (`view` samples it as sRGB, `linear_view` as data) or
    /// `Bc5RgUnorm` (both views sample two linear channels). `levels` holds the
    /// tightly packed block rows of each level, the base first. It is not a
    /// target for [`Self::write`] or rendering.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`](crate::Error::Invalid) if the device lacks BC
    /// compression, `format` is another one, a side is not a nonzero multiple of
    /// four within the device limit, or a level has the wrong length or there
    /// are too many.
    pub fn block_compressed(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        label: &str,
        format: wgpu::TextureFormat,
        size: [u32; 2],
        levels: &[Vec<u8>],
    ) -> Result<Arc<Self>> {
        ensure!(
            device
                .features()
                .contains(wgpu::Features::TEXTURE_COMPRESSION_BC),
            "the device has no BC texture compression"
        );
        let srgb = match format {
            wgpu::TextureFormat::Bc7RgbaUnorm => true,
            wgpu::TextureFormat::Bc5RgUnorm => false,
            _ => return Err(crate::Error::Invalid("unsupported block format".into())),
        };
        let max = device.limits().max_texture_dimension_2d;
        ensure!(
            size.iter()
                .all(|&side| side > 0 && side <= max && side.is_multiple_of(4)),
            "block texture sides must be multiples of four up to {max}"
        );
        let full = size[0].max(size[1]).ilog2() as usize + 1;
        ensure!(
            (1..=full).contains(&levels.len()),
            "block texture needs 1 to {full} levels"
        );
        let blocks = |level: usize| {
            [
                (size[0] >> level).max(1).div_ceil(4),
                (size[1] >> level).max(1).div_ceil(4),
            ]
        };
        for (level, data) in levels.iter().enumerate() {
            let [across, down] = blocks(level);
            ensure!(
                data.len() == across as usize * down as usize * 16,
                "block level {level} has {} bytes",
                data.len()
            );
        }
        let view_formats: &[wgpu::TextureFormat] = if srgb {
            &[wgpu::TextureFormat::Bc7RgbaUnormSrgb]
        } else {
            &[]
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: levels.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC,
            view_formats,
        });
        for (level, data) in levels.iter().enumerate() {
            let [across, down] = blocks(level);
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(across * 16),
                    rows_per_image: Some(down),
                },
                // Copies of compressed formats cover whole blocks.
                wgpu::Extent3d {
                    width: across * 4,
                    height: down * 4,
                    depth_or_array_layers: 1,
                },
            );
        }
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            format: srgb.then_some(wgpu::TextureFormat::Bc7RgbaUnormSrgb),
            ..Default::default()
        });
        let linear_view = texture.create_view(&Default::default());
        Ok(Arc::new(Self {
            id: next_id(),
            texture,
            view,
            linear_view,
            size,
        }))
    }

    /// Upload tightly packed sRGB RGBA8 rows (top row first).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`](crate::Error::Invalid) if `size` is zero or too
    /// large, or `pixels` is not exactly `width * height * 4` bytes.
    pub fn rgba8(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        label: &str,
        size: [u32; 2],
        pixels: &[u8],
    ) -> Result<Arc<Self>> {
        let texture = Self::new(device, label, size)?;
        texture.write(queue, pixels)?;
        Ok(texture)
    }

    /// Replace every texel with tightly packed RGBA8 rows.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`](crate::Error::Invalid) if `pixels` is not exactly
    /// `width * height * 4` bytes.
    pub fn write(&self, queue: &wgpu::Queue, pixels: &[u8]) -> Result<()> {
        let expected = self.size[0] as usize * self.size[1] as usize * 4;
        ensure!(
            pixels.len() == expected,
            "texture upload has {} bytes; {}x{} RGBA8 needs {expected}",
            pixels.len(),
            self.size[0],
            self.size[1]
        );
        self.write_rows(queue, 0, pixels)
    }

    /// Queue consecutive, tightly packed RGBA8 rows at the given vertical offset.
    ///
    /// # Errors
    ///
    /// Returns an error for empty, incomplete or out-of-range rows.
    pub fn write_rows(&self, queue: &wgpu::Queue, start: u32, pixels: &[u8]) -> Result<()> {
        let stride = self.texture.width() as usize * 4;
        let rows = pixels.len() / stride;
        ensure!(
            rows > 0
                && pixels.len().is_multiple_of(stride)
                && rows <= self.texture.height().saturating_sub(start) as usize,
            "invalid texture row range"
        );
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: start,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(self.texture.width() * 4),
                rows_per_image: Some(rows as u32),
            },
            wgpu::Extent3d {
                width: self.texture.width(),
                height: rows as u32,
                depth_or_array_layers: 1,
            },
        );
        Ok(())
    }

    /// Process-unique id of this texture.
    pub fn id(&self) -> u64 {
        self.id
    }
}
