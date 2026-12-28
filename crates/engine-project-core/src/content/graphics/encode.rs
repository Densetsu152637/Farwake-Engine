use super::{
    BlockFormat, Chunk, HEADER, Header, Layout, Stream, VERSION, WINDOW, block, filename,
    index_hash, source, usage,
};
use crate::content::{Mesh, Texture, loaders};
use crate::{Project, Result, schema::read_bounded};
use std::io::Write;

/// Cook every mesh and texture that the project declares, scanning its
/// documents for normal maps once. See [`cook`].
///
/// # Errors
/// Those of [`cook`].
pub fn cook_all(project: &Project) -> Result<()> {
    let normals = usage::normal_only(project)?;
    for asset in project.assets.values() {
        if matches!(asset.kind.as_str(), "mesh" | "texture") {
            cook_one(project, &asset.id, normals.contains(&asset.id))?;
        }
    }
    Ok(())
}

/// Cook one declared mesh or texture into a fresh staging root. Mounted IDs
/// resolve through the project but never write to the mount. Use only in a
/// private staging tree. Finished packs have Unix package data mode 0644.
///
/// A texture whose sides are multiples of four also gets BC7 blocks, or BC5
/// blocks when the project names it only as a normal map; its RGBA8 mips stay
/// in the pack. Blocks come only from the 8-bit [`Texture`] decoder: a float
/// (HDR, EXR) source needs an uncompressed float layout of its own and must not
/// pass through here.
///
/// # Errors
/// Propagates resolution, decode and I/O errors. Existing files are never replaced.
pub fn cook(project: &Project, id: &str) -> Result<()> {
    let normal = source(project, id)?.1 == "texture" && usage::normal_only(project)?.contains(id);
    cook_one(project, id, normal)
}

fn cook_one(project: &Project, id: &str, normal: bool) -> Result<()> {
    let (path, kind, limit) = source(project, id)?;
    let bytes = read_bounded(&path, limit)?;
    let digest = *blake3::hash(&bytes).as_bytes();
    let payload = if kind == "mesh" {
        Payload::Mesh(loaders::decode_mesh(&bytes)?)
    } else {
        let texture = loaders::decode_texture(&bytes)?;
        let blocks = block_levels(&texture, normal);
        Payload::Texture(texture, blocks, normal)
    };
    drop(bytes);
    let header = Header {
        version: VERSION,
        source: digest,
        layout: payload.layout(),
    };
    header.layout.check(kind)?;
    let mut encoded = [b' '; HEADER];
    let (check, metadata) = encoded.split_at_mut(32);
    serde_json::to_writer(&mut *metadata, &header)?;
    check.copy_from_slice(blake3::hash(metadata).as_bytes());
    let mut output = tempfile::NamedTempFile::new_in(&project.root)?;
    output.write_all(&encoded)?;
    let chunks = header.layout.chunks();
    let mut hashes = Vec::with_capacity(chunks.len() * 32);
    let mut staging = Vec::with_capacity(WINDOW);
    for chunk in chunks {
        staging.clear();
        payload.encode(chunk, &mut staging)?;
        hashes.extend_from_slice(blake3::hash(&staging).as_bytes());
        output.write_all(&staging)?;
    }
    output.write_all(&hashes)?;
    output.write_all(&index_hash(&encoded, &hashes))?;
    #[cfg(unix)]
    {
        use std::fs::Permissions;
        use std::os::unix::fs::PermissionsExt;

        // The temporary file starts owner-only. Publish only the finished
        // pack with package data permissions, leaving the source untouched.
        output
            .as_file()
            .set_permissions(Permissions::from_mode(0o644))?;
    }
    output.as_file().sync_all()?;
    output
        .persist_noclobber(project.root.join(filename(id)))
        .map_err(|error| error.error)?;
    Ok(())
}

enum Payload {
    Mesh(Mesh),
    /// The decoded source, the blocks of each mip level (none for RGBA8) and
    /// whether it is a normal map.
    Texture(Texture, Vec<Vec<u8>>, bool),
}

/// The layout packaging gives a texture.
pub(super) fn texture_layout(texture: &Texture, normal: bool) -> Layout {
    let [width, height] = [texture.width, texture.height];
    match (width.is_multiple_of(4) && height.is_multiple_of(4), normal) {
        (false, _) => Layout::Rgba8 { width, height },
        (true, false) => Layout::Bc7 { width, height },
        (true, true) => Layout::Bc5 { width, height },
    }
}

fn block_levels(texture: &Texture, normal: bool) -> Vec<Vec<u8>> {
    let format = match texture_layout(texture, normal) {
        Layout::Bc7 { .. } => BlockFormat::Bc7,
        Layout::Bc5 { .. } => BlockFormat::Bc5,
        Layout::Rgba8 { .. } | Layout::Mesh { .. } => return Vec::new(),
    };
    (0..=texture.width.max(texture.height).ilog2())
        .map(|level| {
            let size = [
                (texture.width >> level).max(1),
                (texture.height >> level).max(1),
            ];
            let mut rgba8 = Vec::with_capacity(size[0] as usize * size[1] as usize * 4);
            for row in 0..size[1] {
                mip_row(texture, row, size, &mut rgba8);
            }
            block::encode(format, size, &rgba8)
        })
        .collect()
}

impl Payload {
    fn layout(&self) -> Layout {
        match self {
            Self::Texture(texture, _, normal) => texture_layout(texture, *normal),
            Self::Mesh(mesh) => {
                let mut min = [f32::INFINITY; 3];
                let mut max = [f32::NEG_INFINITY; 3];
                for vertex in &mesh.vertices {
                    for (i, value) in vertex.position.iter().copied().enumerate() {
                        min[i] = min[i].min(value);
                        max[i] = max[i].max(value);
                    }
                }
                Layout::Mesh {
                    vertices: mesh.vertices.len() as u32,
                    indices: mesh.indices.len() as u32,
                    normals: !mesh.normals.is_empty(),
                    uv2: !mesh.uv2.is_empty(),
                    bounds: [min, max],
                }
            }
        }
    }

    fn encode(&self, chunk: Chunk, out: &mut Vec<u8>) -> Result<()> {
        let records = |stride: u32| {
            (chunk.offset / stride) as usize..((chunk.offset + chunk.bytes) / stride) as usize
        };
        match (self, chunk.stream) {
            (Self::Mesh(mesh), Stream::Vertices) => {
                for i in records(48) {
                    let v = &mesh.vertices[i];
                    let n = mesh.normals.get(i).copied().unwrap_or_default();
                    out.extend(
                        v.position
                            .into_iter()
                            .chain(v.uv)
                            .chain(v.color)
                            .chain(n)
                            .flat_map(f32::to_le_bytes),
                    );
                }
            }
            (Self::Mesh(mesh), Stream::Uv2) => {
                for uv in &mesh.uv2[records(8)] {
                    out.extend(uv.iter().copied().flat_map(f32::to_le_bytes));
                }
            }
            (Self::Mesh(mesh), Stream::Indices) => {
                for index in &mesh.indices[records(4)] {
                    out.extend_from_slice(&index.to_le_bytes());
                }
            }
            (Self::Texture(texture, ..), Stream::Mip { size, pitch, .. }) => {
                for row in records(pitch) {
                    mip_row(texture, row as u32, size, out);
                    out.resize(out.len() + (pitch - size[0] * 4) as usize, 0);
                }
            }
            (Self::Texture(_, blocks, _), Stream::Block { level, size, pitch }) => {
                let row = size[0].div_ceil(4) as usize * 16;
                let level = &blocks[level as usize];
                for index in records(pitch) {
                    out.extend_from_slice(&level[index * row..(index + 1) * row]);
                    out.resize(out.len() + pitch as usize - row, 0);
                }
            }
            _ => return Err(super::invalid()),
        }
        Ok(())
    }
}

// Match desktop material residency, sampling each level from the original.
fn mip_row(texture: &Texture, y: u32, [width, height]: [u32; 2], out: &mut Vec<u8>) {
    let center = |i: u32, input: u32, output: u32| ((2 * i + 1) * input / (2 * output)) as usize;
    let row = center(y, texture.height, height) * texture.width as usize;
    if width == texture.width {
        out.extend_from_slice(&texture.pixels[row * 4..(row + width as usize) * 4]);
        return;
    }
    for x in 0..width {
        let start = (row + center(x, texture.width, width)) * 4;
        out.extend_from_slice(&texture.pixels[start..start + 4]);
    }
}
