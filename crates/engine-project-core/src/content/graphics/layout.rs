use super::{Result, invalid};
use serde::{Deserialize, Serialize};

/// Maximum bytes needed to read a single chunk.
pub const WINDOW: usize = 65536;

/// Layout of one static asset. Each authored LOD has its own mesh asset ID.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Layout {
    /// Top-down unorm bytes, with view colour space chosen by the material.
    Rgba8 {
        /// Base width.
        width: u32,
        /// Base height.
        height: u32,
    },
    /// The [`Layout::Rgba8`] mip chain followed by the same chain as BC7 blocks.
    /// Both sides are multiples of four.
    Bc7 {
        /// Base width.
        width: u32,
        /// Base height.
        height: u32,
    },
    /// The [`Layout::Rgba8`] mip chain followed by the red and green channels as
    /// BC5 blocks. Both sides are multiples of four.
    Bc5 {
        /// Base width.
        width: u32,
        /// Base height.
        height: u32,
    },
    /// Indexed triangles with slot zero in EngineVertex order.
    Mesh {
        /// Vertex count.
        vertices: u32,
        /// Index count.
        indices: u32,
        /// False means all normals are zero for flat shading.
        normals: bool,
        /// Whether slot one is present.
        uv2: bool,
        /// Mesh-space minimum and maximum.
        bounds: [[f32; 3]; 2],
    },
}

/// Destination stream. All numeric words are little endian.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    /// Position, UV, colour, normal (12 floats).
    Vertices,
    /// Second UV (two floats).
    Uv2,
    /// Triangle list (u32).
    Indices,
    /// One level, including the base at zero.
    Mip {
        /// Level number.
        level: u32,
        /// Full level extent.
        size: [u32; 2],
        /// Bytes per padded row.
        pitch: u32,
    },
    /// One level of BC7 or BC5 blocks, as the layout names.
    Block {
        /// Level number.
        level: u32,
        /// Full level extent in pixels.
        size: [u32; 2],
        /// Bytes per padded row of blocks.
        pitch: u32,
    },
}

/// One independently verified copy, aligned to whole records or padded rows.
#[derive(Clone, Copy, Debug)]
pub struct Chunk {
    /// Target buffer or mip.
    pub stream: Stream,
    /// Byte offset within the destination stream, including row padding.
    pub offset: u32,
    /// Exact transfer length.
    pub bytes: u32,
    /// Absolute position in the pack.
    pub file_offset: u64,
}

impl Layout {
    pub(super) fn check(self, kind: &str) -> Result<()> {
        match self {
            Self::Rgba8 {
                width: 1..=8192,
                height: 1..=8192,
            } if kind == "texture" => Ok(()),
            Self::Bc7 { width, height } | Self::Bc5 { width, height }
                if kind == "texture"
                    && (4..=8192).contains(&width)
                    && (4..=8192).contains(&height)
                    && width.is_multiple_of(4)
                    && height.is_multiple_of(4) =>
            {
                Ok(())
            }
            Self::Mesh {
                vertices: 1..=1_000_000,
                indices,
                bounds: [min, max],
                ..
            } if kind == "mesh" => {
                let valid = min
                    .into_iter()
                    .zip(max)
                    .all(|(a, b)| a.is_finite() && b.is_finite() && a <= b);
                if valid && (1..=3_000_000).contains(&indices) && indices.is_multiple_of(3) {
                    Ok(())
                } else {
                    Err(invalid())
                }
            }
            _ => Err(invalid()),
        }
    }

    // The validated source limits bound all products below 2^32 and the
    // number of levels of one chain to 14. No offsets or chunk counts come
    // from disk.
    pub(super) fn chunks(self) -> Vec<Chunk> {
        let mut chunks = Vec::new();
        let mut file_offset = super::HEADER as u64;
        let mut add = |stream, count: u32, stride: u32| {
            let step = WINDOW as u32 / stride * stride;
            let len = count * stride;
            for offset in (0..len).step_by(step as usize) {
                let bytes = step.min(len - offset);
                chunks.push(Chunk {
                    stream,
                    offset,
                    bytes,
                    file_offset,
                });
                file_offset += u64::from(bytes);
            }
        };
        match self {
            Self::Mesh {
                vertices,
                indices,
                uv2,
                ..
            } => {
                add(Stream::Vertices, vertices, 48);
                if uv2 {
                    add(Stream::Uv2, vertices, 8);
                }
                add(Stream::Indices, indices, 4);
            }
            Self::Rgba8 { width, height }
            | Self::Bc7 { width, height }
            | Self::Bc5 { width, height } => {
                let levels = 0..=width.max(height).ilog2();
                let extent = |level: u32| [(width >> level).max(1), (height >> level).max(1)];
                for level in levels.clone() {
                    let size = extent(level);
                    let pitch = (size[0] * 4).next_multiple_of(256);
                    add(Stream::Mip { level, size, pitch }, size[1], pitch);
                }
                if !matches!(self, Self::Rgba8 { .. }) {
                    for level in levels {
                        let size = extent(level);
                        let pitch = (size[0].div_ceil(4) * 16).next_multiple_of(256);
                        add(
                            Stream::Block { level, size, pitch },
                            size[1].div_ceil(4),
                            pitch,
                        );
                    }
                }
            }
        }
        chunks
    }
}

pub(super) fn end(chunks: &[Chunk]) -> Result<u64> {
    let last = chunks.last().ok_or_else(invalid)?;
    Ok(last.file_offset + u64::from(last.bytes))
}
