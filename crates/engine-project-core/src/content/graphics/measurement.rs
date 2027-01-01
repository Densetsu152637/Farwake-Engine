//! Compare v2 pack ranges with texel data and the eager renderer's uploads.
use super::{BlockFormat, Layout, Stream, block, encode, usage};
use crate::content::{Texture, load_texture};
use crate::{Project, Result};

/// One cooked texture against its RGBA8 form, both with a full mip chain.
#[derive(Clone, Copy, Debug)]
pub struct Measurement {
    /// Format that packaging cooks this texture to.
    pub format: BlockFormat,
    /// Tight texel bytes of the RGBA8 chain.
    pub rgba8_memory: u64,
    /// Tight texel bytes of the block chain.
    pub block_memory: u64,
    /// Bytes of the RGBA8 ranges of the pack, with row padding.
    pub rgba8_upload: u64,
    /// Bytes of the block ranges of the pack, with row padding.
    pub block_upload: u64,
    /// Root mean square error of the base level over the kept channels, 0..=255.
    pub rmse: f64,
    /// Largest error of one kept channel of the base level.
    pub max_error: u8,
}

/// Payloads for one declared texture, including those stored only as RGBA8.
#[derive(Debug)]
pub struct TextureMeasurement {
    /// Declared asset identifier.
    pub id: String,
    /// Tight base level, used by the eager renderer for RGBA8.
    pub rgba8_base: u64,
    /// Tight texels of all RGBA8 mips, for the equal-level comparison.
    pub rgba8_mips: u64,
    /// RGBA8 payload in the pack, including row padding.
    pub rgba8_pack: u64,
    /// Optional additional block chain and base-level image error.
    pub blocks: Option<Measurement>,
}

impl TextureMeasurement {
    /// Tight bytes for one eager upload. BC5 needs a built-in lit normal
    /// binding. Other uses of a BC5 source retain all four decoded channels.
    pub fn eager_bytes(&self, bc_enabled: bool, built_in_lit_normal: bool) -> u64 {
        if let Some(blocks) = self.blocks
            && bc_enabled
            && (blocks.format == BlockFormat::Bc7 || built_in_lit_normal)
        {
            return blocks.block_memory;
        }
        self.rgba8_base
    }
}

/// Compare the compressed and uncompressed chains of one texture. Returns
/// `None` for an RGBA8-only texture. Use [`measure_all`] for a project.
///
/// # Errors
/// Propagates texture resolution, read and decode errors.
pub fn measure(project: &Project, id: &str) -> Result<Option<Measurement>> {
    let source = load_texture(&project.resolve_asset_kind(id, &["texture"])?)?;
    Ok(report(id, &source, usage::normal_only(project).contains(id)).blocks)
}

/// Measure each declared texture, scanning the project's texture uses once.
/// As in packaging, incomplete usage information disables BC5 for the batch.
///
/// # Errors
/// Propagates texture resolution, read and decode errors.
pub fn measure_all(project: &Project) -> Result<Vec<TextureMeasurement>> {
    let normals = usage::normal_only(project);
    project
        .assets
        .values()
        .filter(|asset| asset.kind == "texture")
        .map(|asset| {
            let source = load_texture(&project.resolve_asset(&asset.id)?)?;
            Ok(report(&asset.id, &source, normals.contains(&asset.id)))
        })
        .collect()
}

fn report(id: &str, source: &Texture, normal: bool) -> TextureMeasurement {
    let layout = encode::texture_layout(source, normal);
    let (mut rgba8_pack, mut block_upload) = (0, 0);
    for chunk in layout.chunks() {
        match chunk.stream {
            Stream::Block { .. } => block_upload += u64::from(chunk.bytes),
            _ => rgba8_pack += u64::from(chunk.bytes),
        }
    }
    let (mut rgba8_mips, mut block_memory) = (0, 0);
    for level in 0..=source.width.max(source.height).ilog2() {
        let width = u64::from((source.width >> level).max(1));
        let height = u64::from((source.height >> level).max(1));
        rgba8_mips += width * height * 4;
        block_memory += width.div_ceil(4) * height.div_ceil(4) * 16;
    }
    let format = match layout {
        Layout::Bc7 { .. } => Some(BlockFormat::Bc7),
        Layout::Bc5 { .. } => Some(BlockFormat::Bc5),
        _ => None,
    };
    let blocks = format.map(|format| {
        let (rmse, max_error) = base_error(source, format);
        Measurement {
            format,
            rgba8_memory: rgba8_mips,
            block_memory,
            rgba8_upload: rgba8_pack,
            block_upload,
            rmse,
            max_error,
        }
    });
    TextureMeasurement {
        id: id.to_owned(),
        rgba8_base: source.pixels.len() as u64,
        rgba8_mips,
        rgba8_pack,
        blocks,
    }
}

fn base_error(source: &Texture, format: BlockFormat) -> (f64, u8) {
    let blocks = block::encode(format, [source.width, source.height], &source.pixels);
    let decoded = block::decode_base(format, source, &blocks);
    let (mut squares, mut count, mut max_error) = (0_u64, 0_u64, 0_u8);
    for (a, b) in source
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(decoded.as_chunks::<4>().0)
    {
        for channel in 0..format.channels() {
            let error = a[channel].abs_diff(b[channel]);
            squares += u64::from(error) * u64::from(error);
            count += 1;
            max_error = max_error.max(error);
        }
    }
    ((squares as f64 / count as f64).sqrt(), max_error)
}
