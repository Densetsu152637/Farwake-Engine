//! Uploads of a frame's meshes and textures, and the pipeline's mesh list.

use super::lod::{chain_bounds, mesh_bounds, select_level};
use super::material::{lightmap_binding, material_params};
use super::mesh::engine_vertices;
use super::{LocalBounds, SceneInputs, SceneUploads, motion, screen_fraction, world_sphere};
use crate::error::Result;
use crate::renderer::RenderStats;
use crate::renderer::cache::address;
use engine_project::content::{Mesh, Texture};
use engine_project::rendering3d::{
    MeshDraw3D, MeshDrawOptions3D, SceneRenderFrame, StreamFrame, TextureStreamMode,
};
use engine_render_pipeline::{
    GpuContext, GpuMaterialMap, GpuMesh, GpuTexture, SceneMesh, ViewData, names,
    visibility::MeshVisibility,
};
use glam::Mat4;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

impl SceneUploads {
    pub(super) fn upload(
        &mut self,
        gpu: &GpuContext,
        mesh: &Arc<Mesh>,
        stats: &mut RenderStats,
    ) -> Result<Option<Arc<GpuMesh>>> {
        let key = address(mesh);
        if let Some((_, uploaded)) = self.meshes.get(&key) {
            return Ok(uploaded.clone());
        }
        let uploaded = if mesh.vertices.is_empty() {
            None
        } else if mesh.uv2.is_empty() {
            Some(GpuMesh::from_engine_vertices(
                &gpu.device,
                "engine mesh",
                &engine_vertices(mesh),
                &mesh.indices,
            )?)
        } else {
            Some(GpuMesh::from_engine_vertices_with_uv2(
                &gpu.device,
                "engine mesh",
                &engine_vertices(mesh),
                &mesh.uv2,
                &mesh.indices,
            )?)
        };
        stats.mesh_uploads += 1;
        self.meshes.insert(key, (mesh.clone(), uploaded.clone()));
        Ok(uploaded)
    }

    pub(super) fn bounds_of(&mut self, mesh: &Arc<Mesh>) -> Option<LocalBounds> {
        self.bounds
            .entry(address(mesh))
            .or_insert_with(|| (mesh.clone(), mesh_bounds(mesh)))
            .1
    }

    /// The LOD level of `draw` for `view`, keeping `previous` inside its
    /// hysteresis band; level zero when the mesh has no bounds.
    fn select_draw_level(
        &mut self,
        draw: &MeshDraw3D,
        options: &MeshDrawOptions3D,
        view: &ViewData,
        previous: Option<usize>,
    ) -> usize {
        let model = Mat4::from_cols_array_2d(&draw.model);
        match self.bounds_of(&draw.mesh) {
            Some(bounds) => {
                let (center, radius) = world_sphere(bounds, &model);
                let camera = view.camera_position();
                let fraction = screen_fraction(&view.clip_from_view, camera, center, radius);
                select_level(options, fraction, previous)
            }
            None => 0,
        }
    }

    /// The GPU texture of `source`: the stream's persistent texture, else the
    /// cached upload (made and counted in `stats` on first use). Cached keys are
    /// added to `live`.
    fn upload_texture(
        &mut self,
        gpu: &GpuContext,
        source: &Option<Arc<Texture>>,
        streams: &HashMap<usize, Arc<GpuTexture>>,
        live: &mut HashSet<usize>,
        stats: &mut RenderStats,
    ) -> Result<Option<Arc<GpuTexture>>> {
        let Some(source) = source else {
            return Ok(None);
        };
        let key = address(source);
        if let Some(stream) = streams.get(&key) {
            return Ok(Some(stream.clone()));
        }
        live.insert(key);
        if let Some((_, uploaded)) = self.textures.get(&key) {
            return Ok(Some(uploaded.clone()));
        }
        let uploaded = GpuTexture::rgba8(
            &gpu.device,
            &gpu.queue,
            "engine texture",
            [source.width, source.height],
            &source.pixels,
        )?;
        self.textures
            .insert(key, (source.clone(), uploaded.clone()));
        stats.texture_uploads += 1;
        Ok(Some(uploaded))
    }

    // Packed maps are immutable, full-resolution catalog textures. Reuse
    // the same buffer when one image supplies both channels.
    fn upload_map(
        &mut self,
        gpu: &GpuContext,
        source: &Option<Arc<Texture>>,
        live: &mut HashSet<usize>,
        stats: &mut RenderStats,
    ) -> Result<Option<Arc<GpuMaterialMap>>> {
        let Some(source) = source else {
            return Ok(None);
        };
        let key = address(source);
        live.insert(key);
        if let Some((_, map)) = self.maps.get(&key) {
            return Ok(Some(map.clone()));
        }
        let map =
            GpuMaterialMap::rgba8(&gpu.device, [source.width, source.height], &source.pixels)?;
        self.maps.insert(key, (source.clone(), map.clone()));
        stats.texture_uploads += 1;
        Ok(Some(map))
    }

    /// Upload what `frame` needs (after [`super::validate_meshes`] and the sprite
    /// frame validation) and build the pipeline's mesh list. Authored LOD
    /// chains select one level per draw for `view` here, before any camera
    /// prepass; hysteresis memory is per view and draw ID.
    ///
    /// # Errors
    ///
    /// Returns an error if syncing a stream, uploading a mesh or texture, or binding a
    /// lightmap fails.
    pub fn sync<'a>(
        &mut self,
        gpu: &GpuContext,
        frame: &'a SceneRenderFrame,
        view: &ViewData,
    ) -> Result<SceneInputs<'a>> {
        let mut stats = RenderStats::default();
        let mut streams = self.sync_streams(gpu, &frame.streams)?;
        if self.residency.is_some() {
            self.stream_materials(gpu, frame, view, &mut streams, &mut stats)?;
        }
        let mut live_meshes = HashSet::new();
        let mut live_bounds = HashSet::new();
        let mut live_textures = HashSet::new();
        let mut live_maps = HashSet::new();
        let requested = view.features.get(names::HIZ_VISIBILITY) == Some(true);
        let wants_visibility = requested || !frame.mesh_options.is_empty();
        let previous = self.lods.take(view.id, view.reset_history);
        let mut selected_levels = HashMap::new();
        let mut meshes = Vec::with_capacity(frame.meshes.len());
        let mut visibility = Vec::with_capacity(frame.meshes.len());
        for draw in &frame.meshes {
            let options = frame.mesh_options.get(&draw.id);
            let chain: Vec<&Arc<Mesh>> = std::iter::once(&draw.mesh)
                .chain(options.iter().flat_map(|o| o.levels.iter()))
                .collect();
            for mesh in &chain {
                live_meshes.insert(address(mesh));
                live_bounds.insert(address(mesh));
            }
            let level_bounds: Vec<_> = if wants_visibility {
                chain.iter().map(|mesh| self.bounds_of(mesh)).collect()
            } else {
                Vec::new()
            };
            let level = match options.filter(|o| !o.levels.is_empty()) {
                Some(options) => {
                    let previous = previous.get(&draw.id).copied();
                    let level = self.select_draw_level(draw, options, view, previous);
                    selected_levels.insert(draw.id.clone(), level);
                    level
                }
                None => 0,
            };
            let drawn = chain[level];
            let mut pose = motion::PoseUpload {
                gpu,
                stats: &mut stats,
                live: &mut live_meshes,
                uploads: self,
            };
            let Some(mesh) = pose.upload(drawn, level, frame.mesh_motion.get(&draw.id))? else {
                continue;
            };
            let shadow_mesh = if level == 0 {
                None
            } else {
                self.upload(gpu, &draw.mesh, &mut stats)?
            };
            let mut texture = |source: &Option<Arc<Texture>>| {
                self.upload_texture(gpu, source, &streams, &mut live_textures, &mut stats)
            };
            let base_color = texture(&draw.texture)?;
            let metallic_roughness = texture(&draw.metallic_roughness_texture)?;
            let normal_map = texture(&draw.normal_texture)?;
            let mut map = |source: &Option<Arc<Texture>>| {
                self.upload_map(gpu, source, &mut live_maps, &mut stats)
            };
            meshes.push(SceneMesh {
                id: &draw.id,
                mesh,
                world_from_local: Mat4::from_cols_array_2d(&draw.model),
                shader: draw.shader.as_deref(),
                params: material_params(draw),
                base_color,
                metallic_roughness,
                normal_map,
                emissive_map: map(&draw.emissive_texture)?,
                occlusion_map: map(&draw.occlusion_texture)?,
                lightmap: draw.lightmap.as_ref().map(lightmap_binding).transpose()?,
            });
            if wants_visibility {
                visibility.push(MeshVisibility {
                    bounds: chain_bounds(&level_bounds)
                        .map(|(min, max)| (min.to_array(), max.to_array())),
                    occluder: options.is_some_and(|o| o.occluder),
                    shadow_mesh,
                });
            }
        }
        self.lods.store(view.id, selected_levels);
        self.meshes.retain(|key, _| live_meshes.contains(key));
        self.bounds.retain(|key, _| live_bounds.contains(key));
        self.textures.retain(|key, _| live_textures.contains(key));
        stats.cached_meshes = self.meshes.len();
        self.maps.retain(|key, _| live_maps.contains(key));
        stats.cached_textures += self.textures.len() + self.maps.len();
        Ok(SceneInputs {
            meshes,
            visibility: wants_visibility.then_some(visibility),
            stats,
        })
    }

    /// Upload stream frames; returns the stream textures by the address of
    /// the frame `Arc` draws reference.
    fn sync_streams(
        &mut self,
        gpu: &GpuContext,
        frames: &[StreamFrame],
    ) -> Result<HashMap<usize, Arc<GpuTexture>>> {
        let mut by_address = HashMap::new();
        for frame in frames {
            let texture = match frame.mode {
                TextureStreamMode::CpuUpload => self.streams.sync_cpu(
                    &gpu.device,
                    &gpu.queue,
                    &frame.name,
                    frame.size,
                    frame.revision,
                    &frame.texture.pixels,
                )?,
                TextureStreamMode::External => {
                    self.streams
                        .external(&gpu.device, &frame.name, frame.size)?
                }
            };
            by_address.insert(address(&frame.texture), texture);
        }
        Ok(by_address)
    }
}
