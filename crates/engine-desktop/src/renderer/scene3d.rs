//! Host side of the 3D path: engine scene data to `engine-render-pipeline`
//! inputs (GPU meshes/textures, view data, light list) and CPU validation.

use super::RenderStats;
use super::cache::address;
use crate::error::{Result, ensure};
use engine_project::content::{Mesh, Texture};
use engine_render_pipeline::{
    GpuContext, GpuMaterialMap, GpuMesh, GpuTexture, SceneMesh, TextureStreams,
    visibility::MeshVisibility,
};
use glam::Vec3;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

mod camera;
mod indirect;
mod light;
mod lod;
mod material;
mod mesh;
mod motion;
mod residency;
mod upload;
pub use camera::camera_matrix;
#[cfg(feature = "dlss")]
pub(crate) use camera::camera_projection;
pub(crate) use camera::camera_view;
pub use indirect::ActiveIndirectBudgetExceeded;
pub(crate) use indirect::AuthoredIndirectCache;
pub(crate) use light::light_list;
use lod::{LocalBounds, LodSelections, screen_fraction, world_sphere};
pub(super) use mesh::validate_meshes;
pub use residency::TextureResidencyStats;

/// The built-in lit material (`engine::material` contract).
pub const LIT_WGSL: &str = engine_render_pipeline::LIT_WGSL;

/// Arc-keyed GPU uploads of the 3D path (the sprite cache's rules: the same
/// `Arc` means unchanged; entries retain their source so addresses are not
/// reused; entries absent from a frame are released). Stream textures map
/// to the renderer's persistent [`TextureStreams`] textures instead.
#[derive(Default)]
pub(crate) struct SceneUploads {
    meshes: HashMap<usize, (Arc<Mesh>, Option<Arc<GpuMesh>>)>,
    /// Local bounds of every mesh of a drawn LOD chain, by `Arc` address.
    bounds: HashMap<usize, (Arc<Mesh>, Option<LocalBounds>)>,
    textures: HashMap<usize, (Arc<Texture>, Arc<GpuTexture>)>,
    maps: HashMap<usize, (Arc<Texture>, Arc<GpuMaterialMap>)>,
    residency: Option<residency::Cache<Arc<GpuTexture>>>,
    lods: LodSelections,
    /// The persistent textures of external streams.
    pub streams: TextureStreams,
}

/// A frame's 3D inputs, borrowing the frame.
pub(crate) struct SceneInputs<'a> {
    /// The meshes to draw.
    pub meshes: Vec<SceneMesh<'a>>,
    /// Camera visibility metadata in `meshes` order. Present when a draw
    /// authors LODs or an occluder, or the camera requests Hi-Z visibility;
    /// absent keeps the unchanged direct path.
    pub visibility: Option<Vec<MeshVisibility>>,
    /// Upload and cache counters.
    pub stats: RenderStats,
}
