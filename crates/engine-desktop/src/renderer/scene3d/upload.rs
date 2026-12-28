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
mod tests {
    use super::*;
    use crate::{DeviceFeatureRequest, GpuRequirements, WgpuOptions};
    use engine_project::Project;
    use engine_project::content::graphics::{attach, cook};
    use engine_project::content::load_texture;

    fn read_level(
        gpu: &GpuContext,
        texture: &wgpu::Texture,
        level: u32,
        blocks: [u32; 2],
    ) -> Vec<u8> {
        let pitch = (blocks[0] * 16).next_multiple_of(256);
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("block readback"),
            size: u64::from(pitch * blocks[1]),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                mip_level: level,
                ..texture.as_image_copy()
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(pitch),
                    rows_per_image: Some(blocks[1]),
                },
            },
            wgpu::Extent3d {
                width: blocks[0] * 4,
                height: blocks[1] * 4,
                depth_or_array_layers: 1,
            },
        );
        gpu.queue.submit([encoder.finish()]);
        buffer.map_async(wgpu::MapMode::Read, .., |result| result.unwrap());
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        let mapped = buffer.get_mapped_range(..).unwrap();
        mapped
            .chunks(pitch as usize)
            .flat_map(|row| row[..blocks[0] as usize * 16].iter().copied())
            .collect()
    }

    fn block_texture_project() -> (tempfile::TempDir, Project) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(
            root.join("mesh.cgmesh"),
            "CGMESH 1\nvertex -1 -1 0 0 0\nvertex 1 -1 0 1 0\nvertex 0 1 0 0 1\n",
        )
        .unwrap();
        std::fs::write(
            root.join("scene.json"),
            r#"{"schema":1,"scene_id":"scene","entities":[
                {"id":"camera","name":"Camera","components":{
                    "Transform":{"position":[0,0,4]},"Camera3D":{}}},
                {"id":"mesh","name":"Mesh","components":{"Transform":{"position":[0,0,0]},
                    "MeshRenderer":{"mesh":"mesh-asset"}}}
            ]}"#,
        )
        .unwrap();
        std::fs::write(root.join("material.json"), r#"{"normal_texture":"normal"}"#).unwrap();
        std::fs::write(
            root.join("project.json"),
            r#"{"schema":1,"name":"blocks","startup_scene":"scene.json","assets":[
                {"id":"mesh-asset","kind":"mesh","path":"mesh.cgmesh"},
                {"id":"colour","path":"c.png","kind":"texture"},
                {"id":"normal","path":"n.png","kind":"texture"}
            ]}"#,
        )
        .unwrap();
        for name in ["c.png", "n.png"] {
            image::RgbaImage::from_fn(32, 16, |x, y| {
                image::Rgba([x as u8 * 8, y as u8 * 16, 200, 255])
            })
            .save(root.join(name))
            .unwrap();
        }
        let project = Project::load(root.join("project.json")).unwrap();
        (dir, project)
    }

    fn gpu_without_bc() -> GpuContext {
        // The engine's default device enables BC whenever possible. Request a new
        // device directly so a BC-capable adapter exercises the fallback too.
        let instance = GpuContext::instance();
        let adapter = pollster::block_on(GpuContext::request_adapter(
            &instance,
            None,
            &WgpuOptions::default(),
        ))
        .unwrap();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("texture upload without BC"),
            required_features: wgpu::Features::empty(),
            ..Default::default()
        }))
        .unwrap();
        GpuContext::from_device(instance, adapter, device, queue)
    }

    #[test]
    #[ignore = "needs a GPU adapter"]
    fn attached_bc7_falls_back_to_decoded_rgba8_without_device_compression() {
        let (_dir, project) = block_texture_project();
        cook(&project, "colour").unwrap();
        let colour = Arc::new(load_texture(&project.resolve_asset("colour").unwrap()).unwrap());
        let _colour_attachment = attach(&project, "colour", &colour).unwrap();
        assert_eq!(cooked(&colour).unwrap().format, BlockFormat::Bc7);

        let gpu = gpu_without_bc();
        assert!(
            !gpu.device
                .features()
                .contains(wgpu::Features::TEXTURE_COMPRESSION_BC)
        );
        let uploaded = SceneUploads::default()
            .upload_texture(
                &gpu,
                &Some(colour.clone()),
                TextureBinding::FullChannels,
                &mut LiveUploads::default(),
            )
            .unwrap()
            .unwrap();
        assert_eq!(
            uploaded.texture.format(),
            wgpu::TextureFormat::Rgba8UnormSrgb
        );
        let pixels = engine_render_wgpu::read_texture_rgba(
            &gpu,
            &uploaded.texture,
            colour.width,
            colour.height,
        )
        .unwrap();
        assert_eq!(pixels, colour.pixels);
        gpu.check_errors().unwrap();
    }

    #[test]
    #[ignore = "needs a GPU with BC texture compression"]
    fn attached_bc7_blocks_replace_the_rgba8_upload_and_bc5_waits_for_the_shader() {
        let (_dir, project) = block_texture_project();
        let requirements = GpuRequirements::default()
            .with(
                DeviceFeatureRequest::new("block textures")
                    .prefer(wgpu::Features::TEXTURE_COMPRESSION_BC),
            )
            .unwrap();
        let gpu = GpuContext::headless_with_options(&WgpuOptions {
            requirements,
            ..Default::default()
        })
        .unwrap();
        assert!(
            gpu.device
                .features()
                .contains(wgpu::Features::TEXTURE_COMPRESSION_BC),
            "this test needs an adapter with BC compression"
        );
        let mut uploads = SceneUploads::default();
        let mut upload = |source: &Arc<Texture>| {
            uploads
                .upload_texture(
                    &gpu,
                    &Some(source.clone()),
                    TextureBinding::FullChannels,
                    &mut LiveUploads::default(),
                )
                .unwrap()
                .unwrap()
        };
        let decode =
            |id: &str| Arc::new(load_texture(&project.resolve_asset(id).unwrap()).unwrap());
        let plain = decode("colour");
        assert_eq!(
            upload(&plain).texture.format(),
            wgpu::TextureFormat::Rgba8UnormSrgb
        );

        cook(&project, "colour").unwrap();
        cook(&project, "normal").unwrap();
        let colour = decode("colour");
        let _colour_attachment = attach(&project, "colour", &colour).unwrap();
        let gpu_colour = upload(&colour);
        assert_eq!(
            gpu_colour.texture.format(),
            wgpu::TextureFormat::Bc7RgbaUnorm
        );
        assert_eq!(gpu_colour.texture.mip_level_count(), 6);
        assert_eq!(
            read_level(&gpu, &gpu_colour.texture, 0, [8, 4]),
            cooked(&colour).unwrap().levels[0]
        );

        // This uploader requests all channels, so only a lit normal binding
        // elsewhere may use the two-channel pack.
        let normal = decode("normal");
        let _normal_attachment = attach(&project, "normal", &normal).unwrap();
        assert_eq!(cooked(&normal).unwrap().format, BlockFormat::Bc5);
        assert_eq!(
            upload(&normal).texture.format(),
            wgpu::TextureFormat::Rgba8UnormSrgb
        );
    }

    fn shared_normal_frame(project: &Project) -> (SceneRenderFrame, ViewData) {
        let normal = Arc::new(load_texture(&project.resolve_asset("normal").unwrap()).unwrap());
        let runtime = engine_project::Runtime::new(project.clone()).unwrap();
        let mut frame = runtime.extract_scene_frame().unwrap();
        frame.meshes[0].normal_texture = Some(normal.clone());
        let mut custom = frame.meshes[0].clone();
        custom.id = "custom".into();
        custom.shader = Some(Arc::from(crate::LIT_WGSL));
        custom.texture = Some(normal.clone());
        custom.metallic_roughness_texture = Some(normal);
        let mut unlit = frame.meshes[0].clone();
        unlit.id = "unlit".into();
        unlit.material.unlit = true;
        frame.meshes.extend([custom, unlit]);
        let view = ViewData::new(
            engine_render_pipeline::ViewId::MAIN,
            Mat4::IDENTITY,
            glam::camera::rh::proj::directx::perspective(
                std::f32::consts::FRAC_PI_2,
                1.0,
                0.1,
                100.0,
            ),
            [8, 8],
            [8, 8],
        )
        .unwrap();
        (frame, view)
    }

    #[test]
    fn only_builtin_lit_normal_bindings_accept_two_channel_blocks() {
        let (_dir, project) = block_texture_project();
        let (frame, _) = shared_normal_frame(&project);
        let bindings = frame.meshes.iter().map(TextureBinding::normal);
        let formats: Vec<_> = bindings
            .map(|binding| binding.block_format(BlockFormat::Bc5))
            .collect();
        assert_eq!(formats, [Some(wgpu::TextureFormat::Bc5RgUnorm), None, None]);
        for binding in [TextureBinding::LitNormal, TextureBinding::FullChannels] {
            assert_eq!(
                binding.block_format(BlockFormat::Bc7),
                Some(wgpu::TextureFormat::Bc7RgbaUnorm)
            );
        }
    }

    #[test]
    #[ignore = "needs a GPU with BC texture compression"]
    fn attached_bc5_refresh_replaces_only_the_compressed_representation() {
        let gpu = GpuContext::headless_with_options(&WgpuOptions::default()).unwrap();
        assert!(
            gpu.device
                .features()
                .contains(wgpu::Features::TEXTURE_COMPRESSION_BC)
        );
        let (_dir, project) = block_texture_project();
        let (mut frame, view) = shared_normal_frame(&project);
        let mut uploads = SceneUploads::default();
        let source = frame.meshes[0].normal_texture.as_ref().unwrap();
        let plain = uploads.sync(&gpu, &frame, &view).unwrap();
        let rgba = plain.meshes[0].normal_map.as_ref().unwrap();
        assert_eq!(rgba.texture.format(), wgpu::TextureFormat::Rgba8UnormSrgb);
        cook(&project, "normal").unwrap();
        let old_attachment = attach(&project, "normal", source).unwrap();
        let initial = cooked(source).unwrap();
        let first = uploads.sync(&gpu, &frame, &view).unwrap();
        let compressed = first.meshes[0].normal_map.as_ref().unwrap();
        assert_eq!(compressed.texture.format(), wgpu::TextureFormat::Bc5RgUnorm);
        assert_eq!(first.stats.texture_uploads, 1);
        assert_eq!(first.meshes[1].base_color.as_ref().unwrap().id(), rgba.id());
        let current_attachment = attach(&project, "normal", source).unwrap();
        drop(old_attachment);
        assert!(!Arc::ptr_eq(&initial, &cooked(source).unwrap()));
        let next = uploads.sync(&gpu, &frame, &view).unwrap();
        assert_eq!(
            (next.stats.texture_uploads, next.stats.cached_textures),
            (1, 2)
        );
        assert_ne!(
            next.meshes[0].normal_map.as_ref().unwrap().id(),
            compressed.id()
        );
        assert_eq!(next.meshes[1].base_color.as_ref().unwrap().id(), rgba.id());
        drop(current_attachment);
        assert!(cooked(source).is_none());
        let fallback = uploads.sync(&gpu, &frame, &view).unwrap();
        assert_eq!(
            fallback.meshes[0].normal_map.as_ref().unwrap().id(),
            rgba.id()
        );
        assert_eq!(fallback.stats.cached_textures, 1);
        let _stream_attachment = attach(&project, "normal", source).unwrap();
        frame.streams.push(StreamFrame {
            name: "live".into(),
            mode: TextureStreamMode::CpuUpload,
            size: [source.width, source.height],
            revision: 1,
            texture: source.clone(),
        });
        let streamed = uploads.sync(&gpu, &frame, &view).unwrap();
        let stream = streamed.meshes[0].normal_map.as_ref().unwrap();
        assert_eq!(stream.texture.format(), wgpu::TextureFormat::Rgba8UnormSrgb);
        assert_eq!(
            streamed.meshes[1].base_color.as_ref().unwrap().id(),
            stream.id()
        );
        assert_eq!(streamed.stats.cached_textures, 0);
        gpu.check_errors().unwrap();
    }

    #[test]
    #[ignore = "needs a GPU with BC texture compression"]
    fn attached_bc5_failed_refresh_evicts_warm_blocks_and_reuses_decoded_pixels() {
        let gpu = GpuContext::headless_with_options(&WgpuOptions::default()).unwrap();
        assert!(
            gpu.device
                .features()
                .contains(wgpu::Features::TEXTURE_COMPRESSION_BC)
        );
        for failure in ["missing", "stale", "corrupt"] {
            let (_dir, project) = block_texture_project();
            let (frame, view) = shared_normal_frame(&project);
            let source = frame.meshes[0].normal_texture.as_ref().unwrap();
            let mut uploads = SceneUploads::default();
            cook(&project, "normal").unwrap();
            let _attachment = attach(&project, "normal", source).unwrap();
            let before = uploads.sync(&gpu, &frame, &view).unwrap();
            assert_eq!(
                before.meshes[0]
                    .normal_map
                    .as_ref()
                    .unwrap()
                    .texture
                    .format(),
                wgpu::TextureFormat::Bc5RgUnorm
            );
            let rgba = before.meshes[1].base_color.as_ref().unwrap();
            let pack = std::fs::read_dir(&project.root)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .find(|path| path.extension().is_some_and(|ext| ext == "pack"))
                .unwrap();
            match failure {
                "missing" => std::fs::remove_file(pack).unwrap(),
                "stale" => {
                    let pixels = source
                        .pixels
                        .chunks_exact(4)
                        .map(|p| format!("{} {} {} ", p[0], p[1], p[2]))
                        .collect::<String>();
                    std::fs::write(
                        project.resolve_asset("normal").unwrap(),
                        format!("P3 32 16 255 {pixels}"),
                    )
                    .unwrap();
                }
                _ => std::fs::write(pack, b"truncated").unwrap(),
            }
            assert!(attach(&project, "normal", source).is_none(), "{failure}");
            assert!(cooked(source).is_none());
            let after = uploads.sync(&gpu, &frame, &view).unwrap();
            let normal = after.meshes[0].normal_map.as_ref().unwrap();
            assert_eq!(normal.texture.format(), wgpu::TextureFormat::Rgba8UnormSrgb);
            assert_eq!(normal.id(), rgba.id(), "{failure}");
            assert_eq!(
                (after.stats.texture_uploads, after.stats.cached_textures),
                (0, 1)
            );
        }
        gpu.check_errors().unwrap();
    }

    #[test]
    #[ignore = "needs a GPU with BC texture compression"]
    fn attached_bc5_uploads_every_normal_mip_and_keeps_full_channel_bindings_separate() {
        let gpu = GpuContext::headless_with_options(&WgpuOptions::default()).unwrap();
        assert!(
            gpu.device
                .features()
                .contains(wgpu::Features::TEXTURE_COMPRESSION_BC)
        );
        let (_dir, project) = block_texture_project();
        cook(&project, "normal").unwrap();
        let (mut frame, view) = shared_normal_frame(&project);
        let source = frame.meshes[0].normal_texture.as_ref().unwrap().clone();
        let _normal_attachment = attach(&project, "normal", &source).unwrap();
        let blocks = cooked(&source).unwrap();
        assert_eq!(blocks.format, BlockFormat::Bc5);
        let mut uploads = SceneUploads::default();
        let inputs = uploads.sync(&gpu, &frame, &view).unwrap();
        let normal = inputs.meshes[0].normal_map.as_ref().unwrap();
        assert_eq!(normal.texture.format(), wgpu::TextureFormat::Bc5RgUnorm);
        assert_eq!(normal.texture.mip_level_count(), 6);
        assert_eq!(blocks.levels.len(), 6);
        for (level, bytes) in blocks.levels.iter().enumerate() {
            let size = blocks.size.map(|side| (side >> level).max(1).div_ceil(4));
            assert_eq!(
                read_level(&gpu, &normal.texture, level as u32, size),
                *bytes
            );
        }
        let custom = &inputs.meshes[1];
        let full = custom.normal_map.as_ref().unwrap();
        assert_eq!(full.texture.format(), wgpu::TextureFormat::Rgba8UnormSrgb);
        assert_eq!(custom.base_color.as_ref().unwrap().id(), full.id());
        assert_eq!(custom.metallic_roughness.as_ref().unwrap().id(), full.id());
        assert_eq!(
            inputs.meshes[2].normal_map.as_ref().unwrap().id(),
            full.id()
        );
        assert_eq!(
            (inputs.stats.texture_uploads, inputs.stats.cached_textures),
            (2, 2)
        );
        let (compressed_id, full_id) = (normal.id(), full.id());
        frame.meshes.swap(0, 1);
        let inputs = uploads.sync(&gpu, &frame, &view).unwrap();
        assert_eq!(inputs.stats.texture_uploads, 0);
        assert_eq!(inputs.meshes[0].normal_map.as_ref().unwrap().id(), full_id);
        assert_eq!(
            inputs.meshes[1].normal_map.as_ref().unwrap().id(),
            compressed_id
        );
        frame.meshes.truncate(1);
        let inputs = uploads.sync(&gpu, &frame, &view).unwrap();
        assert_eq!(
            (inputs.stats.texture_uploads, inputs.stats.cached_textures),
            (0, 1)
        );
        frame.meshes[0].shader = None;
        let inputs = uploads.sync(&gpu, &frame, &view).unwrap();
        assert_eq!(
            (inputs.stats.texture_uploads, inputs.stats.cached_textures),
            (1, 2)
        );
        assert_eq!(
            inputs.meshes[0]
                .normal_map
                .as_ref()
                .unwrap()
                .texture
                .format(),
            wgpu::TextureFormat::Bc5RgUnorm
        );
        assert_eq!(inputs.meshes[0].base_color.as_ref().unwrap().id(), full_id);
        gpu.check_errors().unwrap();
    }

    #[test]
    #[ignore = "needs a GPU adapter"]
    fn attached_bc5_without_device_compression_preserves_rgba8_in_every_binding() {
        let gpu = gpu_without_bc();
        assert!(
            !gpu.device
                .features()
                .contains(wgpu::Features::TEXTURE_COMPRESSION_BC)
        );
        let (_dir, project) = block_texture_project();
        cook(&project, "normal").unwrap();
        let (frame, view) = shared_normal_frame(&project);
        let source = frame.meshes[0].normal_texture.as_ref().unwrap();
        let _normal_attachment = attach(&project, "normal", source).unwrap();
        assert_eq!(cooked(source).unwrap().format, BlockFormat::Bc5);
        let mut uploads = SceneUploads::default();
        let inputs = uploads.sync(&gpu, &frame, &view).unwrap();
        let normal = inputs.meshes[0].normal_map.as_ref().unwrap();
        assert_eq!(normal.texture.format(), wgpu::TextureFormat::Rgba8UnormSrgb);
        assert_eq!(normal.texture.mip_level_count(), 1);
        let bytes = engine_render_wgpu::read_texture_rgba(
            &gpu,
            &normal.texture,
            source.width,
            source.height,
        )
        .unwrap();
        assert_eq!(bytes, source.pixels);
        assert_eq!(
            (inputs.stats.texture_uploads, inputs.stats.cached_textures),
            (1, 1)
        );
        for mesh in &inputs.meshes {
            assert_eq!(mesh.normal_map.as_ref().unwrap().id(), normal.id());
        }
        assert_eq!(
            inputs.meshes[1].base_color.as_ref().unwrap().id(),
            normal.id()
        );
        assert_eq!(
            inputs.meshes[1].metallic_roughness.as_ref().unwrap().id(),
            normal.id()
        );
        gpu.check_errors().unwrap();
    }

    #[test]
    #[ignore = "needs a GPU with BC texture compression"]
    fn a_packaged_runtime_load_on_a_default_device_uploads_bc7_base_colour() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(
            root.join("mesh.cgmesh"),
            "CGMESH 1\nvertex -1 -1 0 0 0\nvertex 1 -1 0 1 0\nvertex 0 1 0 0 1\n",
        )
        .unwrap();
        std::fs::write(
            root.join("scene.json"),
            r#"{"schema":1,"scene_id":"scene","entities":[
                {"id":"camera","name":"Camera","components":{
                    "Transform":{"position":[0,0,4]},"Camera3D":{}}},
                {"id":"mesh","name":"Mesh","components":{"Transform":{"position":[0,0,0]},
                    "MeshRenderer":{"mesh":"mesh-asset","texture":"colour"}}}
            ]}"#,
        )
        .unwrap();
        std::fs::write(
            root.join("project.json"),
            r#"{"schema":1,"name":"blocks","startup_scene":"scene.json","assets":[
                {"id":"mesh-asset","kind":"mesh","path":"mesh.cgmesh"},
                {"id":"colour","kind":"texture","path":"c.png"}
            ]}"#,
        )
        .unwrap();
        image::RgbaImage::from_pixel(32, 16, image::Rgba([40, 80, 120, 255]))
            .save(root.join("c.png"))
            .unwrap();
        let project = Project::load(root.join("project.json")).unwrap();
        cook(&project, "colour").unwrap();
        let runtime = engine_project::Runtime::new(project).unwrap();
        let frame = runtime.extract_scene_frame().unwrap();

        let gpu = GpuContext::headless_with_options(&WgpuOptions::default()).unwrap();
        let drawn = SceneUploads::default()
            .upload_texture(
                &gpu,
                &frame.meshes[0].texture,
                TextureBinding::FullChannels,
                &mut LiveUploads::default(),
            )
            .unwrap()
            .unwrap();
        assert_eq!(drawn.texture.format(), wgpu::TextureFormat::Bc7RgbaUnorm);
        assert_eq!(drawn.texture.mip_level_count(), 6);
    }

    #[test]
    #[ignore = "needs a GPU adapter"]
    fn a_distant_caster_casts_the_level_its_shadow_bias_allows() {
        use engine_project::Camera2D;
        use engine_project::content::Vertex;
        use engine_project::rendering3d::MeshMaterial;
        use engine_project::runtime::RenderFrame;

        let quad = |half: f32| {
            Arc::new(Mesh {
                uv2: vec![],
                normals: vec![],
                vertices: [[-half, -half], [half, -half], [half, half], [-half, half]]
                    .into_iter()
                    .map(|[x, y]| Vertex {
                        position: [x, y, 0.0],
                        uv: [0.0; 2],
                        color: [1.0; 4],
                    })
                    .collect(),
                indices: vec![0, 1, 2, 0, 2, 3],
            })
        };
        let chain = [quad(0.5), quad(0.4), quad(0.3)];
        let mut frame = SceneRenderFrame {
            particle_emitters: false,
            indirect: None,
            applied_origin: [0.0; 3],
            scene_time: 0.0,
            mesh_options: Default::default(),
            mesh_motion: Default::default(),
            sprites: RenderFrame {
                camera: Camera2D {
                    logical_size: [8, 8],
                    ..Default::default()
                },
                draws: vec![],
            },
            camera3d: None,
            meshes: vec![MeshDraw3D {
                lightmap: None,
                id: "caster".into(),
                mesh: chain[0].clone(),
                texture: None,
                metallic_roughness_texture: None,
                normal_texture: None,
                emissive_texture: None,
                occlusion_texture: None,
                // Ten units away: the screen fraction is far below both thresholds.
                model: Mat4::from_translation(glam::Vec3::new(0.0, 0.0, -10.0)).to_cols_array_2d(),
                material: MeshMaterial::default().into(),
                shader: None,
            }],
            lights: vec![],
            post: Default::default(),
            ray_tracing: None,
            materials2d: Default::default(),
            lighting2d: None,
            fog_volumes: vec![],
            streams: vec![],
        };
        let view = ViewData::new(
            engine_render_pipeline::ViewId::MAIN,
            Mat4::IDENTITY,
            glam::camera::rh::proj::directx::perspective(
                std::f32::consts::FRAC_PI_2,
                1.0,
                0.1,
                100.0,
            ),
            [8, 8],
            [8, 8],
        )
        .unwrap();
        let gpu = GpuContext::headless_with_options(&WgpuOptions::default()).unwrap();
        let mut uploads = SceneUploads::default();
        // The camera draws level two. The bias picks the caster's level, never a coarser
        // one than the camera's; `None` means the caster uses the camera mesh.
        for (bias, caster) in [(0, Some(0)), (1, Some(1)), (7, None)] {
            frame.mesh_options.insert(
                "caster".into(),
                MeshDrawOptions3D {
                    levels: chain[1..].to_vec(),
                    policy: engine_mesh_lod::ScreenSizeLods {
                        thresholds: vec![0.5, 0.2],
                        cull_below: None,
                        hysteresis: 0.1,
                    },
                    occluder: false,
                    shadow_bias: bias,
                }
                .into(),
            );
            let inputs = uploads.sync(&gpu, &frame, &view).unwrap();
            let shadow = inputs.visibility.unwrap().remove(0).shadow_mesh;
            let expected = caster.map(|level: usize| {
                uploads
                    .upload(&gpu, &chain[level], &mut RenderStats::default())
                    .unwrap()
                    .unwrap()
            });
            match (shadow, expected) {
                (None, None) => {}
                (Some(shadow), Some(expected)) => {
                    assert!(Arc::ptr_eq(&shadow, &expected), "bias {bias}");
                }
                (shadow, expected) => panic!(
                    "bias {bias}: shadow mesh {}, expected {}",
                    shadow.is_some(),
                    expected.is_some()
                ),
            }
        }
    }
}
