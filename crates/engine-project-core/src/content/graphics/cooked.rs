//! The cooked blocks of loaded textures, and what they save.

use super::{BlockFormat, Layout, Pack, Stream, WINDOW, block, encode, filename, usage};
use crate::content::{Texture, load_texture, loaders};
use crate::{Project, Result};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError, Weak};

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

// The slot itself identifies one refresh. Its weak source pins the allocation
// without retaining any pixels. Only the loader owns the block chain.
struct Slot {
    source: Weak<Texture>,
    blocks: OnceLock<Arc<CookedTexture>>,
}

type Attached = HashMap<usize, Weak<Slot>>;
static ATTACHED: LazyLock<Mutex<Attached>> = LazyLock::new(Mutex::default);

/// Owns one generation of a decoded texture's optional GPU blocks.
/// Keep this guard alive until the last upload. Dropping it never removes a
/// newer attachment, and snapshots already acquired by renderers remain valid.
#[must_use = "keep the attachment alive while rendering the texture"]
pub struct TextureAttachment(Arc<Slot>);

impl TextureAttachment {
    fn begin(source: &Arc<Texture>) -> Self {
        let slot = Arc::new(Slot {
            source: Arc::downgrade(source),
            blocks: OnceLock::new(),
        });
        // A pending refresh hides its predecessor before the first file probe.
        ATTACHED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(Arc::as_ptr(source) as usize, Arc::downgrade(&slot));
        Self(slot)
    }

    fn is_current(&self, attached: &Attached) -> bool {
        attached
            .get(&(self.0.source.as_ptr() as usize))
            .is_some_and(|current| current.as_ptr() == Arc::as_ptr(&self.0))
    }

    fn publish(self, id: &str, result: Result<Option<CookedTexture>>) -> Option<Self> {
        let blocks = match result {
            Ok(blocks) => Arc::new(blocks?),
            Err(error) => {
                tracing::warn!(asset = id, %error, "graphics pack rejected; uploading RGBA8");
                return None;
            }
        };
        let attached = ATTACHED.lock().unwrap_or_else(PoisonError::into_inner);
        if !self.is_current(&attached) {
            return None;
        }
        self.0.blocks.set(blocks).ok()?;
        drop(attached);
        Some(self)
    }
}

impl Drop for TextureAttachment {
    fn drop(&mut self) {
        let mut attached = ATTACHED.lock().unwrap_or_else(PoisonError::into_inner);
        if self.is_current(&attached) {
            attached.remove(&(self.0.source.as_ptr() as usize));
        }
    }
}

/// Snapshot the current verified mip chain, if its loader still owns it.
pub fn cooked(source: &Arc<Texture>) -> Option<Arc<CookedTexture>> {
    let attached = ATTACHED.lock().unwrap_or_else(PoisonError::into_inner);
    let slot = attached.get(&(Arc::as_ptr(source) as usize))?.upgrade()?;
    if slot.source.as_ptr() != Arc::as_ptr(source) {
        return None;
    }
    slot.blocks.get().cloned()
}

fn has_pack(project: &Project, id: &str) -> bool {
    match project.root.join(filename(id)).try_exists() {
        Ok(present) => present,
        Err(error) => {
            tracing::warn!(asset = id, %error, "graphics pack unavailable; uploading RGBA8");
            false
        }
    }
}

fn snapshot(path: &std::path::Path) -> Result<(Texture, [u8; 32])> {
    loaders::load_texture_with(path, |texture, bytes| {
        (texture, *blake3::hash(bytes).as_bytes())
    })
}

/// Decode a texture once. A matching pack adds an optional, scoped mip chain.
/// Missing, stale or damaged packs leave the decoded pixels available.
///
/// # Errors
/// Returns source resolution, bounded read or texture decoding errors.
pub fn load_for_render(
    project: &Project,
    id: &str,
) -> Result<(Arc<Texture>, Option<TextureAttachment>)> {
    let path = project.resolve_asset_kind(id, &["texture"])?;
    if !has_pack(project, id) {
        return Ok((Arc::new(load_texture(&path)?), None));
    }
    let (texture, digest) = snapshot(&path)?;
    let source = Arc::new(texture);
    let attachment =
        TextureAttachment::begin(&source).publish(id, read(project, id, &source, digest));
    Ok((source, attachment))
}

/// Refresh an existing texture. This re-decodes the source to verify its
/// pixels. Prefer [`load_for_render`] for a new texture. A failed refresh
/// leaves only RGBA8, even if an earlier guard is still alive.
pub fn attach(project: &Project, id: &str, source: &Arc<Texture>) -> Option<TextureAttachment> {
    let pending = TextureAttachment::begin(source);
    if !has_pack(project, id) {
        return None;
    }
    let result = project
        .resolve_asset_kind(id, &["texture"])
        .and_then(|path| snapshot(&path))
        .and_then(|(texture, digest)| {
            if texture != **source {
                return Err(super::invalid());
            }
            drop(texture);
            read(project, id, source, digest)
        });
    pending.publish(id, result)
}

fn read(
    project: &Project,
    id: &str,
    source: &Texture,
    digest: [u8; 32],
) -> Result<Option<CookedTexture>> {
    let mut pack = Pack::open_known(project, id, digest)?;
    let (format, size) = match pack.layout() {
        Layout::Bc7 { width, height } => (BlockFormat::Bc7, [width, height]),
        Layout::Bc5 { width, height } => (BlockFormat::Bc5, [width, height]),
        Layout::Rgba8 { .. } | Layout::Mesh { .. } => return Ok(None),
    };
    if size != [source.width, source.height] {
        return Err(super::invalid());
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn superseded_completions_and_drops_cannot_publish_or_retire_a_newer_slot() {
        let source = Arc::new(Texture {
            width: 4,
            height: 4,
            pixels: vec![0; 64],
        });
        let payload = || {
            Ok(Some(CookedTexture {
                size: [4, 4],
                format: BlockFormat::Bc7,
                levels: vec![vec![0; 16]],
            }))
        };
        let first = TextureAttachment::begin(&source)
            .publish("a", payload())
            .unwrap();
        let stale = TextureAttachment::begin(&source);
        assert!(cooked(&source).is_none());
        let latest = TextureAttachment::begin(&source)
            .publish("a", payload())
            .unwrap();
        let snapshot = cooked(&source).unwrap();
        assert!(stale.publish("a", payload()).is_none());
        drop(first);
        assert!(Arc::ptr_eq(&snapshot, &cooked(&source).unwrap()));
        let weak = Arc::downgrade(&snapshot);
        drop(latest);
        assert!(cooked(&source).is_none());
        assert_eq!(snapshot.size, [4, 4]);
        drop(snapshot);
        assert!(weak.upgrade().is_none());
    }
}
