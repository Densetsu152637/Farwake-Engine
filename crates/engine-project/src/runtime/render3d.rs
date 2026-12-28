//! Scene frame extraction: the 3D camera, meshes, lights, post-processing and particles on top
//! of the 2D layer.
use super::retained::Pass;
use super::*;
use crate::content::Texture;
use crate::rendering3d::*;
use std::sync::Arc;

mod camera;
mod fog_volumes;
mod light;
mod lit2d;
mod mesh;
mod particles;
mod post;
mod status;

use camera::frame_camera;
use light::extract_lights;
use lit2d::lighting2d_settings;

pub(super) use camera::active_camera3d;
pub(super) use mesh::{check_lightmap, is_drawn_mesh};

impl Runtime {
    /// Extract immutable scene snapshots. A 3D camera redirects mesh renderers to
    /// the depth-tested world pass; sprites and UI retain their 2D behavior.
    ///
    /// Only the mesh draws are kept between extractions ([`Self::extraction_delta`]).
    ///
    /// # Errors
    ///
    /// A `render.*` diagnostic for a missing or wrong-kind asset, a missing `Transform` or an
    /// exceeded frame limit, and the errors of the components that fail validation, of
    /// unreadable shader, graph or LUT files and of transforms that cannot be resolved.
    ///
    /// # Panics
    ///
    /// When the host removed a resource the runtime keeps in its world (see [`Runtime`]).
    pub fn extract_scene_frame(&self) -> Result<SceneRenderFrame> {
        let mut frame = self.extract_scene_2d()?;
        let world = self.app.world();
        let Some((entity, camera)) = active_camera3d(world) else {
            return Ok(frame);
        };
        let camera = frame_camera(world, camera)?;
        frame.indirect = camera
            .lighting
            .indirect
            .as_ref()
            .map(|id| {
                self.content.indirect.get(id).cloned().ok_or_else(|| {
                    crate::Error::new(
                        "render.indirect.unknown",
                        format!("Unknown indirect asset {id}"),
                    )
                })
            })
            .transpose()?;
        frame.applied_origin = crate::world::coordinates::render_origin(world);
        frame.scene_time = self.elapsed;
        frame.particle_emitters = crate::walk::with::<crate::particles::ParticleEmitter>(world)
            .any(|e| {
                e.get::<crate::particles::ParticleEmitter>()
                    .is_some_and(|emitter| emitter.enabled)
            });
        let camera_world = crate::world_transform(world, entity)?.matrix;
        let baked = self.active_scene().baked_lights.as_ref().filter(|baked| {
            camera.lighting.indirect.as_ref() == Some(&baked.asset)
                && frame
                    .indirect
                    .as_ref()
                    .is_some_and(|a| !a.lightmaps.is_empty())
        });
        let lights = extract_lights(world, baked)?;
        let culler = self.culler(world, entity, &camera, &camera_world, &lights);
        frame.camera3d = Some(CameraInstance3D {
            camera,
            world: camera_world,
        });
        let indirect = frame.indirect.clone();
        let pass = Pass {
            culler: culler.as_ref(),
            lit_2d: frame.lighting2d.is_some(),
            fragments_drawn: world
                .contains_resource::<crate::simulation::physics::FragmentRenderer>(),
            indirect: indirect.as_deref(),
            scratch: self.scratch.get(),
        };
        let stats = self.collect_meshes(&mut frame, &pass)?;
        self.stats.set(stats);
        frame.lights = lights;
        frame.fog_volumes = fog_volumes::extract(world)?;
        frame.post = self.extract_post(entity, true)?;
        frame.ray_tracing = self
            .app
            .world()
            .get::<crate::raytracing::RayTracing>(entity)
            .cloned();
        if let Some(rt) = &frame.ray_tracing {
            rt.validate()?;
        }
        weather::apply(&mut frame, weather::pulse(world, entity, self.elapsed))?;
        Ok(frame)
    }
    /// The sprite layer of [`Self::extract_scene_frame`] and nothing else: the 2D draws with
    /// their material and lit textures, without the 3D meshes, lights and post-processing.
    /// A presenter that keeps a history of past frames' sprites calls this for every tick
    /// and extracts the full scene frame once per presented frame.
    ///
    /// # Errors
    ///
    /// The errors of the 2D part of [`Self::extract_scene_frame`].
    ///
    /// # Panics
    ///
    /// When the host removed a resource the runtime keeps in its world (see [`Runtime`]).
    pub fn extract_scene_sprites(&self) -> Result<RenderFrame> {
        Ok(self.extract_scene_2d()?.sprites)
    }
    /// The 2D part of a scene frame: sprites and UI draws, the 2D materials and the 2D lighting.
    /// Under an active 3D camera the meshes the 3D pass draws are not part of it (they are
    /// never cloned, transformed or hashed for the 2D layer); meshes that stay 2D are.
    fn extract_scene_2d(&self) -> Result<SceneRenderFrame> {
        let world = self.app.world();
        let mut streams = Vec::new();
        let three_d = active_camera3d(world).is_some();
        let lit_2d = lighting2d_settings(world).is_some();
        let fragments_drawn =
            world.contains_resource::<crate::simulation::physics::FragmentRenderer>();
        let mut frame = SceneRenderFrame::from(if three_d {
            self.extract_frame_without(
                |entity| is_drawn_mesh(world, entity, lit_2d, fragments_drawn),
                &mut streams,
            )?
        } else {
            self.extract_frame_without(|_| false, &mut streams)?
        });
        frame.streams = streams;
        let draws = draw_positions(&frame);
        for entity in crate::walk::with::<MeshMaterial>(world) {
            #[allow(clippy::expect_used)]
            // Invariant: the walk yields only `MeshMaterial` entities.
            let material = entity
                .get::<MeshMaterial>()
                .expect("filtered to MeshMaterial");
            material.validate()?;
            // A mesh of the 3D pass has no 2D draw to attach the material to, and its record
            // resolves the shader itself: no lookup IDs are built for it.
            if three_d
                && !entity.contains::<SpriteRenderer>()
                && is_drawn_mesh(world, &entity, lit_2d, fragments_drawn)
            {
                continue;
            }
            let id = entity_key(&entity);
            let shader = self.material_shader(material)?;
            for prefix in ["sprite", "mesh"] {
                let draw_id = format!("{prefix}:{id}");
                if let Some(&position) = draws.get(draw_id.as_str()) {
                    if let Some(texture) = &material.texture {
                        frame.sprites.draws[position].texture =
                            Some(self.resolve_texture(texture, &mut frame.streams)?);
                    }
                    let mut material = material.clone();
                    material.unlit = true;
                    frame.materials2d.insert(
                        draw_id,
                        MaterialSnapshot {
                            material,
                            shader: shader.clone(),
                        },
                    );
                }
            }
        }
        frame.lighting2d = self.extract_lighting2d(&mut frame)?;
        Ok(frame)
    }
    /// The source of shader asset `id` (`lit_2d` selects the lit 2D compilation of a material
    /// graph), read or compiled by `load` the first time and kept for the runtime's life: the
    /// project's assets do not change under a running runtime, and the same source is needed
    /// for every extracted frame. A failed load is not kept. [`Self::reload_shader_asset`]
    /// drops a source so the next extraction loads it again.
    fn cached_shader(
        &self,
        id: &str,
        lit_2d: bool,
        load: impl FnOnce() -> Result<Arc<str>>,
    ) -> Result<Arc<str>> {
        let key = (id.to_owned(), lit_2d);
        if let Some(source) = self.shaders.borrow().get(&key) {
            return Ok(source.clone());
        }
        let source = load()?;
        self.shaders.borrow_mut().insert(key, source.clone());
        Ok(source)
    }
    /// Forget the cached source of `shader` or `graph` asset `id`, after the host changed its
    /// file: the next extraction reads or compiles it again.
    pub fn reload_shader_asset(&self, id: &str) {
        self.shader_epoch.set(self.shader_epoch.get() + 1);
        self.shaders
            .borrow_mut()
            .retain(|(cached, _), _| cached != id);
    }
    /// A catalog texture, or the current frame of a `stream:<name>` texture
    /// stream (recorded once in `streams`).
    pub(super) fn resolve_texture(
        &self,
        id: &str,
        streams: &mut Vec<StreamFrame>,
    ) -> Result<Arc<Texture>> {
        if let Some(name) = id.strip_prefix(STREAM_TEXTURE_PREFIX) {
            let stream = self
                .app
                .world()
                .get_resource::<TextureStreams>()
                .and_then(|streams| streams.get(name))
                .ok_or_else(|| Error::new("render.texture_stream.unknown", name))?;
            if !streams.iter().any(|s| s.name == stream.name) {
                streams.push(stream.clone());
            }
            return Ok(stream.texture.clone());
        }
        self.content
            .textures
            .get(id)
            .cloned()
            .ok_or_else(|| Error::new("render.texture.unknown", id))
    }
    pub(super) fn material_shader(&self, material: &MeshMaterial) -> Result<Option<Arc<str>>> {
        material
            .shader
            .as_ref()
            .map(|id| {
                let asset = self
                    .project
                    .assets
                    .get(id)
                    .ok_or_else(|| Error::new("render.shader.unknown", id))?;
                match asset.kind.as_str() {
                    "shader" => self.cached_shader(id, false, || {
                        let bytes = crate::schema::read_bounded(
                            &self.project.resolve_asset(id)?,
                            16 * 1024 * 1024,
                        )?;
                        String::from_utf8(bytes)
                            .map(Arc::<str>::from)
                            .map_err(|e| Error::new("render.shader.invalid", e.to_string()))
                    }),
                    "graph" => self.cached_shader(id, false, || {
                        let document = crate::graphs::load_graph(&self.project, id)?;
                        if document.kind != engine_material_graph::KIND {
                            return Err(Error::new(
                                "render.shader.kind",
                                format!("{id}: graph kind must be material"),
                            ));
                        }
                        engine_material_graph::compile_material(&document)
                            .map(|compiled| Arc::<str>::from(compiled.source))
                            .map_err(|diagnostics| {
                                crate::graphs::into_error(diagnostics, &asset.path)
                            })
                    }),
                    _ => Err(Error::new("render.shader.kind", id)),
                }
            })
            .transpose()
    }
}

/// The stable authored ID of an entity, or `entity:<bits>` for one without.
fn entity_key(entity: &EntityRef) -> String {
    entity
        .get::<AuthoredId>()
        .map(|id| id.id.clone())
        .unwrap_or_else(|| format!("entity:{}", entity.id().to_bits()))
}

/// Where each draw of the frame stands in `frame.sprites.draws`, by draw ID.
fn draw_positions(frame: &SceneRenderFrame) -> BTreeMap<String, usize> {
    let mut positions = BTreeMap::new();
    for (position, draw) in frame.sprites.draws.iter().enumerate() {
        positions.entry(draw.id.clone()).or_insert(position);
    }
    positions
}
