//! Loading `tileset` and `tilemap` project assets (shared by the runtime and MCP tools).
use crate::{Error, Project, Result};
use engine_tilemap::{Tilemap, Tileset};
use std::path::Path;

const MAX_ASSET_BYTES: u64 = 16 * 1024 * 1024;

/// Converts a tilemap-crate failure into a project diagnostic with the same code.
#[doc(hidden)]
pub fn mapped(error: engine_tilemap::Error) -> Error {
    Error::new(error.code(), error.message())
}

/// Loads and validates the `tileset` asset `id`, including that its texture asset exists and
/// that every atlas rectangle fits the texture.
///
/// # Errors
/// The asset lookup, read and tileset validation errors.
pub fn load_tileset(project: &Project, id: &str) -> Result<(Tileset, [u32; 2])> {
    let asset = project.require_asset(id, "tileset")?;
    let path = crate::confined_file(&project.root, &asset.path)?;
    let tileset = engine_core::EngineApp::timed_load(
        "tileset",
        &path,
        || crate::schema::read_bounded(&path, MAX_ASSET_BYTES),
        |bytes| Tileset::from_json(&bytes).map_err(mapped),
    )?;
    let size = texture_size(project, tileset.texture())?;
    tileset.validate_texture(size[0], size[1]).map_err(mapped)?;
    Ok((tileset, size))
}

/// Pixel size of the project `texture` asset.
///
/// # Errors
/// The texture asset lookup and decode errors.
pub fn texture_size(project: &Project, texture: &str) -> Result<[u32; 2]> {
    project.require_asset(texture, "texture")?;
    let path = project.resolve_asset(texture)?;
    // PNG headers give the size without decoding; other supported formats (PPM) decode fully.
    if let Ok((width, height)) = image::image_dimensions(&path) {
        return Ok([width, height]);
    }
    let decoded = crate::content::load_texture(&path)?;
    let (width, height) = (decoded.width, decoded.height);
    Ok([width, height])
}

/// Loads and validates the `tilemap` asset `id` against `tileset` (rule tiles are resolved).
///
/// # Errors
/// The asset lookup, read and tilemap validation errors.
pub fn load_tilemap(project: &Project, id: &str, tileset: &Tileset) -> Result<Tilemap> {
    let asset = project.require_asset(id, "tilemap")?;
    let path = crate::confined_file(&project.root, &asset.path)?;
    load_tilemap_file(&path, Some(tileset))
}

/// Reads a confined map file. Project validation checks the map on its own,
/// and each entity using the map supplies its tileset for rule resolution.
///
/// # Errors
/// The bounded read and tilemap validation errors.
pub(crate) fn load_tilemap_file(path: &Path, tileset: Option<&Tileset>) -> Result<Tilemap> {
    engine_core::EngineApp::timed_load(
        "tilemap",
        path,
        || crate::schema::read_bounded(path, MAX_ASSET_BYTES),
        |bytes| Tilemap::from_json(&bytes, tileset).map_err(mapped),
    )
}
