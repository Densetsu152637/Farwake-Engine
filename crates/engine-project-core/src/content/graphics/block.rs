//! BC7 and BC5 blocks of the mip levels of an 8-bit texture.

use crate::content::Texture;
use block_compression::decode::decompress_blocks_as_rgba8;
use block_compression::encode::compress_rgba8;
use block_compression::{BC7Settings, CompressionVariant};

/// Block format of a cooked texture. Both use 16 bytes per 4x4 block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockFormat {
    /// Four channels; the material chooses the sRGB or linear view.
    Bc7,
    /// Two linear channels (red and green), such as the XY of a tangent-space normal.
    Bc5,
}

impl BlockFormat {
    /// Channels of the source that the format keeps, starting at red.
    pub fn channels(self) -> usize {
        match self {
            Self::Bc7 => 4,
            Self::Bc5 => 2,
        }
    }

    fn variant(self, opaque: bool) -> CompressionVariant {
        match self {
            Self::Bc5 => CompressionVariant::BC5,
            Self::Bc7 if opaque => CompressionVariant::BC7(BC7Settings::opaque_basic()),
            Self::Bc7 => CompressionVariant::BC7(BC7Settings::alpha_basic()),
        }
    }
}

/// Tightly packed block rows of a level of `size` pixels, from its RGBA8 rows.
/// Partial blocks repeat the edge texels.
pub(super) fn encode(format: BlockFormat, size: [u32; 2], rgba8: &[u8]) -> Vec<u8> {
    let [width, height] = size;
    let [full_width, full_height] = [width.next_multiple_of(4), height.next_multiple_of(4)];
    let mut padded = Vec::with_capacity(full_width as usize * full_height as usize * 4);
    for y in 0..full_height {
        let start = (y.min(height - 1) * width) as usize * 4;
        let row = &rgba8[start..start + width as usize * 4];
        padded.extend_from_slice(row);
        for _ in width..full_width {
            padded.extend_from_slice(&row[row.len() - 4..]);
        }
    }
    let opaque = padded
        .as_chunks::<4>()
        .0
        .iter()
        .all(|texel| texel[3] == 255);
    let variant = format.variant(opaque);
    let mut blocks = vec![0; variant.blocks_byte_size(full_width, full_height)];
    compress_rgba8(
        variant,
        &padded,
        &mut blocks,
        full_width,
        full_height,
        full_width * 4,
    );
    blocks
}

/// RGBA8 rows of the base level of `texture` as its blocks decode. BC5 decodes to
/// zero blue and alpha.
pub(super) fn decode_base(format: BlockFormat, texture: &Texture, blocks: &[u8]) -> Vec<u8> {
    let size = [texture.width, texture.height];
    let mut decoded = vec![0; size[0] as usize * size[1] as usize * 4];
    decompress_blocks_as_rgba8(
        format.variant(false),
        size[0],
        size[1],
        blocks,
        &mut decoded,
    );
    decoded
}
