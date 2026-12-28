//! Uploads of a frame's meshes and textures, and the pipeline's mesh list.

use super::lod::{chain_bounds, mesh_bounds, select_level};
use super::material::{lightmap_binding, material_params};
use super::mesh::engine_vertices;
use super::{LocalBounds, SceneInputs, SceneUploads, motion, screen_fraction, world_sphere};
use crate::error::Result;
use crate::renderer::RenderStats;
use crate::renderer::cache::address;
use engine_project::content::graphics::{BlockFormat, CookedTexture, cooked};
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
use std::sync::{Arc, Weak};

#[derive(Clone, Copy)]
enum TextureBinding {
    FullChannels,
    LitNormal,
}

impl TextureBinding {
    fn normal(draw: &MeshDraw3D) -> Self {
        if draw.shader.is_none() && !draw.material.unlit {
            Self::LitNormal
        } else {
            Self::FullChannels
        }
    }

    fn block_format(self, format: BlockFormat) -> Option<wgpu::TextureFormat> {
        match (format, self) {
            (BlockFormat::Bc7, _) => Some(wgpu::TextureFormat::Bc7RgbaUnorm),
            (BlockFormat::Bc5, Self::LitNormal) => Some(wgpu::TextureFormat::Bc5RgUnorm),
            (BlockFormat::Bc5, Self::FullChannels) => None,
        }
    }
}

/// A script can bind a normal-only asset in a four-channel slot in the same frame.
/// Keep the decoded pixels and compressed mip chain independent under the source key.
pub(super) struct CachedTexture {
    source: Arc<Texture>,
    rgba8: Option<Arc<GpuTexture>>,
    compressed: Option<(Weak<CookedTexture>, Arc<GpuTexture>)>,
    // Count only successful uploads. GpuTexture queues these same slices verbatim.
    #[cfg(test)]
    queued_bytes: usize,
}

#[derive(Default)]
struct LiveTexture {
    blocks: Option<Arc<CookedTexture>>,
    rgba8: bool,
    compressed: bool,
}

impl CachedTexture {
    fn upload(
        &mut self,
        gpu: &GpuContext,
        binding: TextureBinding,
        live: &mut LiveTexture,
        stats: &mut RenderStats,
    ) -> Result<Arc<GpuTexture>> {
        let uploaded = if let Some(blocks) = &live.blocks
            && let Some(format) = binding.block_format(blocks.format)
        {
            live.compressed = true;
            // A new attachment to the same decoded source can replace every mip.
            let generation = Arc::downgrade(blocks);
            if let Some((previous, texture)) = &self.compressed
                && Weak::ptr_eq(previous, &generation)
            {
                return Ok(texture.clone());
            }
            let texture = GpuTexture::block_compressed(
                &gpu.device,
                &gpu.queue,
                "engine texture",
                format,
                blocks.size,
                &blocks.levels,
            )?;
            #[cfg(test)]
            {
                self.queued_bytes += blocks.levels.iter().map(Vec::len).sum::<usize>();
            }
            self.compressed = Some((generation, texture.clone()));
            texture
        } else {
            live.rgba8 = true;
            if let Some(texture) = &self.rgba8 {
                return Ok(texture.clone());
            }
            let texture = GpuTexture::rgba8(
                &gpu.device,
                &gpu.queue,
                "engine texture",
                [self.source.width, self.source.height],
                &self.source.pixels,
            )?;
            #[cfg(test)]
            {
                self.queued_bytes += self.source.pixels.len();
            }
            self.rgba8 = Some(texture.clone());
            texture
        };
        stats.texture_uploads += 1;
        Ok(uploaded)
    }
}

#[derive(Default)]
struct LiveUploads {
    streams: HashMap<usize, Arc<GpuTexture>>,
    meshes: HashSet<usize>,
    bounds: HashSet<usize>,
    textures: HashMap<usize, LiveTexture>,
    maps: HashSet<usize>,
    stats: RenderStats,
}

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

    /// Streams take precedence. Eager uploads count each representation once
    /// and mark just the representations this view needs for retention.
    fn upload_texture(
        &mut self,
        gpu: &GpuContext,
        source: &Option<Arc<Texture>>,
        binding: TextureBinding,
        live: &mut LiveUploads,
    ) -> Result<Option<Arc<GpuTexture>>> {
        let Some(source) = source else {
            return Ok(None);
        };
        let key = address(source);
        if let Some(stream) = live.streams.get(&key) {
            return Ok(Some(stream.clone()));
        }
        // Resolve the attachment once per source per frame, even if several draws
        // use it. A renderer may be given a device opened without BC support.
        let active = live.textures.entry(key).or_insert_with(|| LiveTexture {
            blocks: if gpu
                .device
                .features()
                .contains(wgpu::Features::TEXTURE_COMPRESSION_BC)
            {
                cooked(source)
            } else {
                None
            },
            ..Default::default()
        });
        match self.textures.entry(key) {
            std::collections::hash_map::Entry::Occupied(mut entry) => entry
                .get_mut()
                .upload(gpu, binding, active, &mut live.stats)
                .map(Some),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let mut cached = CachedTexture {
                    source: source.clone(),
                    rgba8: None,
                    compressed: None,
                    #[cfg(test)]
                    queued_bytes: 0,
                };
                let texture = cached.upload(gpu, binding, active, &mut live.stats)?;
                entry.insert(cached);
                Ok(Some(texture))
            }
        }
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
        let mut live = LiveUploads {
            streams: self.sync_streams(gpu, &frame.streams)?,
            ..Default::default()
        };
        if self.residency.is_some() {
            self.stream_materials(gpu, frame, view, &mut live.streams, &mut live.stats)?;
        }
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
                live.meshes.insert(address(mesh));
                live.bounds.insert(address(mesh));
            }
            let level_bounds: Vec<_> = if wants_visibility {
                chain.iter().map(|mesh| self.bounds_of(mesh)).collect()
            } else {
                Vec::new()
            };
            let level = match options.filter(|o| !o.levels.is_empty()) {
                Some(options) => {
                    let previous = previous.get(draw.id.as_str()).copied();
                    let level = self.select_draw_level(draw, options, view, previous);
                    selected_levels.insert(draw.id.to_string(), level);
                    level
                }
                None => 0,
            };
            let drawn = chain[level];
            let mut pose = motion::PoseUpload {
                gpu,
                stats: &mut live.stats,
                live: &mut live.meshes,
                uploads: self,
            };
            let Some(mesh) = pose.upload(drawn, level, frame.mesh_motion.get(&draw.id))? else {
                continue;
            };
            // A caster is at most the authored shadow bias coarser than level zero, and
            // never coarser than the camera level.
            let shadow_level = level.min(options.map_or(0, |o| o.shadow_bias as usize));
            let shadow_mesh = if shadow_level == level {
                None
            } else {
                self.upload(gpu, chain[shadow_level], &mut live.stats)?
            };
            let mut texture = |source: &Option<Arc<Texture>>, binding| {
                self.upload_texture(gpu, source, binding, &mut live)
            };
            let base_color = texture(&draw.texture, TextureBinding::FullChannels)?;
            let metallic_roughness = texture(
                &draw.metallic_roughness_texture,
                TextureBinding::FullChannels,
            )?;
            let normal_map = texture(&draw.normal_texture, TextureBinding::normal(draw))?;
            let mut map = |source: &Option<Arc<Texture>>| {
                self.upload_map(gpu, source, &mut live.maps, &mut live.stats)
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
        let stats = self.retain_live(live);
        Ok(SceneInputs {
            meshes,
            visibility: wants_visibility.then_some(visibility),
            stats,
        })
    }

    fn retain_live(&mut self, live: LiveUploads) -> RenderStats {
        let mut stats = live.stats;
        self.meshes.retain(|key, _| live.meshes.contains(key));
        self.bounds.retain(|key, _| live.bounds.contains(key));
        self.maps.retain(|key, _| live.maps.contains(key));
        self.textures.retain(|key, cached| {
            let Some(active) = live.textures.get(key) else {
                return false;
            };
            if !active.rgba8 {
                cached.rgba8 = None;
            }
            if !active.compressed {
                cached.compressed = None;
            }
            stats.cached_textures += usize::from(active.rgba8) + usize::from(active.compressed);
            true
        });
        stats.cached_meshes = self.meshes.len();
        stats.cached_textures += self.maps.len();
        stats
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

#[cfg(test)]
mod tests;
