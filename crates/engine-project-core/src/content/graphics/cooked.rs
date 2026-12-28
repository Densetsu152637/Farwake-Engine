//! The cooked blocks of loaded textures, and what they save.

use super::{BlockFormat, Layout, Pack, Stream, WINDOW, block, encode, filename, usage};
use crate::content::{Texture, load_texture};
use crate::{Project, Result};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError, Weak};

/// The block-compressed mip chain of one texture.
#[derive(Debug)]
pub struct CookedTexture {
    /// Block format of every level.
    pub format: BlockFormat,
    /// Base width and height in pixels.
    pub size: [u32; 2],
    /// Tightly packed block rows of each level, the base first.
    pub levels: Vec<Vec<u8>>,
}

type Attached = HashMap<usize, (Weak<Texture>, Arc<CookedTexture>)>;

// Keyed by the address of the decoded source. The weak handle keeps that
// address from being reused while the entry exists.
static ATTACHED: LazyLock<Mutex<Attached>> = LazyLock::new(Mutex::default);

/// The blocks attached to this decoded texture, if any.
pub fn cooked(source: &Arc<Texture>) -> Option<Arc<CookedTexture>> {
    let attached = ATTACHED.lock().unwrap_or_else(PoisonError::into_inner);
    let (owner, blocks) = attached.get(&(Arc::as_ptr(source) as usize))?;
    (owner.strong_count() > 0).then(|| blocks.clone())
}

/// Attach the blocks of the pack of `id` to `source`, its decoded texture, for
/// renderers to upload. Returns false and leaves `source` to its RGBA8 pixels
/// when there is no pack or it holds no blocks; a stale or damaged pack is also
/// logged. Reads the source file and the pack, so call it from a loader.
pub fn attach(project: &Project, id: &str, source: &Arc<Texture>) -> bool {
    if !project.root.join(filename(id)).is_file() {
        return false;
    }
    match read(project, id) {
        Ok(Some(blocks)) if blocks.size == [source.width, source.height] => {
            let mut attached = ATTACHED.lock().unwrap_or_else(PoisonError::into_inner);
            attached.retain(|_, (owner, _)| owner.strong_count() > 0);
            attached.insert(
                Arc::as_ptr(source) as usize,
                (Arc::downgrade(source), Arc::new(blocks)),
            );
            true
        }
        Ok(_) => false,
        Err(error) => {
            tracing::warn!(asset = id, %error, "graphics pack rejected; uploading RGBA8");
            false
        }
    }
}

fn read(project: &Project, id: &str) -> Result<Option<CookedTexture>> {
    let mut pack = Pack::open(project, id)?;
    let (format, size) = match pack.layout() {
        Layout::Bc7 { width, height } => (BlockFormat::Bc7, [width, height]),
        Layout::Bc5 { width, height } => (BlockFormat::Bc5, [width, height]),
        Layout::Rgba8 { .. } | Layout::Mesh { .. } => return Ok(None),
    };
    let mut staging = vec![0; WINDOW];
    let mut levels: Vec<Vec<u8>> = Vec::new();
    for index in 0..pack.chunks().len() {
        let Stream::Block {
            level,
            size: extent,
            pitch,
        } = pack.chunks()[index].stream
        else {
            continue;
        };
        if level as usize == levels.len() {
            levels.push(Vec::new());
        }
        let row = extent[0].div_ceil(4) as usize * 16;
        // Chunks hold whole padded rows in order.
        for padded in pack.read(index, &mut staging)?.chunks(pitch as usize) {
            levels[level as usize].extend_from_slice(&padded[..row]);
        }
    }
    Ok(Some(CookedTexture {
        format,
        size,
        levels,
    }))
}

/// One cooked texture against its RGBA8 form, both with a full mip chain.
#[derive(Clone, Copy, Debug)]
pub struct Measurement {
    /// Format that packaging cooks this texture to.
    pub format: BlockFormat,
    /// GPU texel bytes of the RGBA8 chain.
    pub rgba8_memory: u64,
    /// GPU texel bytes of the block chain.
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

/// Compress the texture `id` in memory as packaging would and compare it with its
/// source. Returns None for a texture that stays RGBA8 (a side that is not a
/// multiple of four).
///
/// # Errors
/// Propagates resolution, decode and project scan errors.
pub fn measure(project: &Project, id: &str) -> Result<Option<Measurement>> {
    let source = load_texture(&project.resolve_asset_kind(id, &["texture"])?)?;
    let normals = usage::normal_only(project)?;
    let layout = encode::texture_layout(&source, normals.contains(id));
    let format = match layout {
        Layout::Bc7 { .. } => BlockFormat::Bc7,
        Layout::Bc5 { .. } => BlockFormat::Bc5,
        Layout::Rgba8 { .. } | Layout::Mesh { .. } => return Ok(None),
    };
    let (mut rgba8_upload, mut block_upload) = (0, 0);
    for chunk in layout.chunks() {
        match chunk.stream {
            Stream::Block { .. } => block_upload += u64::from(chunk.bytes),
            _ => rgba8_upload += u64::from(chunk.bytes),
        }
    }
    let (mut rgba8_memory, mut block_memory) = (0, 0);
    for level in 0..=source.width.max(source.height).ilog2() {
        let size = [
            (source.width >> level).max(1),
            (source.height >> level).max(1),
        ];
        rgba8_memory += u64::from(size[0]) * u64::from(size[1]) * 4;
        block_memory += u64::from(size[0].div_ceil(4)) * u64::from(size[1].div_ceil(4)) * 16;
    }
    let blocks = block::encode(format, [source.width, source.height], &source.pixels);
    let decoded = block::decode_base(format, &source, &blocks);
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
    Ok(Some(Measurement {
        format,
        rgba8_memory,
        block_memory,
        rgba8_upload,
        block_upload,
        rmse: (squares as f64 / count as f64).sqrt(),
        max_error,
    }))
}
