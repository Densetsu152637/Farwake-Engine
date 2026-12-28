//! Materials on 2D sprites: the same material WGSL as 3D meshes, composed
//! against the sprite implementation of `engine::material` (one per-draw
//! uniform, unlit) and submitted through the backend-neutral sprite path.

use super::scene3d::LIT_WGSL;
use super::shader_checks::TargetChecks;
use super::vertex::vertex_layout;
use crate::error::{Result, bail};
use bytemuck::Zeroable;
use engine_project::rendering3d::LitMaterialSnapshot2D;
use engine_project::rendering3d::MaterialSnapshot;
use engine_render::{
    DrawUniform, RenderBackend, RenderDevice, ShaderHandle, ShaderInterface, ShaderResource,
    ShaderSource, UniformSlot,
};
use engine_render_pipeline::MaterialParams;
use engine_render_pipeline::sprite_lighting::{
    SPRITE_LIT_WGSL, SpriteLightingUniform, SpriteMaterialUniforms, SpriteTextureMaps,
};
use engine_render_pipeline::{MaterialTarget, SourceCache, compose_material};
use glam::Mat4;
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// Composed, reflected and checked sprite material shader.
fn interface(id: &str, source: &str) -> Result<(String, ShaderInterface)> {
    let composed = compose_material(source, MaterialTarget::Sprite)?;
    let interface = ShaderInterface::reflect(&ShaderResource::new(
        id,
        ShaderSource::wgsl(composed.clone()),
    ))?;
    interface.check_vertex_layout(&vertex_layout())?;
    interface.check_uniforms(&uniforms(
        &MaterialSnapshot {
            material: Default::default(),
            shader: None,
        },
        Mat4::IDENTITY,
        &interface,
    )?)?;
    Ok((composed, interface))
}

/// Check a sprite material before any GPU resource is created.
pub(super) fn validate(
    checks: &mut TargetChecks,
    id: &str,
    material: &MaterialSnapshot,
) -> Result<()> {
    material.material.validate()?;
    checks.check(id, material.shader.as_ref(), |source| {
        interface(id, source).map(drop)
    })
}

/// Check that a lit 2D material composes and matches the sprite vertex layout and
/// uniforms, before any GPU resource is created.
pub(super) fn validate_lit(
    checks: &mut TargetChecks,
    id: &str,
    material: &LitMaterialSnapshot2D,
) -> Result<()> {
    material.material.validate()?;
    checks.check(id, material.shader.as_ref(), |source| {
        lit_interface(id, source).map(drop)
    })
}

/// Composed, reflected and checked lit sprite material shader.
fn lit_interface(id: &str, source: &str) -> Result<(String, ShaderInterface)> {
    let composed = compose_material(source, MaterialTarget::SpriteLit)?;
    let interface = ShaderInterface::reflect(&ShaderResource::new(
        id,
        ShaderSource::wgsl(composed.clone()),
    ))?;
    interface.check_vertex_layout(&vertex_layout())?;
    let uniforms = vec![
        DrawUniform::from_pod(
            "clip from world",
            UniformSlot::new(0, 0),
            &Mat4::IDENTITY.to_cols_array(),
        ),
        DrawUniform::from_pod("material", UniformSlot::new(2, 0), &[[0.0f32; 4]; 2]),
        DrawUniform::from_pod(
            "SpriteLit",
            UniformSlot::new(2, 1),
            &SpriteLightingUniform::zeroed(),
        ),
        DrawUniform::from_pod("maps", UniformSlot::new(2, 2), &[0.0f32; 4]),
    ];
    interface.check_uniforms(&uniforms)?;
    Ok((composed, interface))
}

fn uniforms(
    material: &MaterialSnapshot,
    clip_from_world: Mat4,
    interface: &ShaderInterface,
) -> Result<Vec<DrawUniform>> {
    let m = &material.material;
    let flag = |b: bool| if b { 1.0f32 } else { 0.0 };
    let values = [
        m.tint,
        [
            flag(m.unlit),
            m.metallic,
            m.roughness,
            flag(m.receive_shadows),
        ],
    ];
    interface
        .uniform_bindings()
        .map(
            |(binding, _)| match (binding.slot.group, binding.slot.binding) {
                (0, 0) => Ok(DrawUniform::from_pod(
                    "clip from world",
                    UniformSlot::new(0, 0),
                    &clip_from_world.to_cols_array(),
                )),
                (2, 0) => Ok(DrawUniform::from_pod(
                    "material",
                    UniformSlot::new(2, 0),
                    &values,
                )),
                (2, 2) => Ok(DrawUniform::from_pod(
                    "maps",
                    UniformSlot::new(2, 2),
                    &[0.0f32, m.normal_scale, 0.0, 0.0],
                )),
                slot => bail!("unsupported material uniform slot {slot:?}"),
            },
        )
        .collect()
}

/// The device shaders of one material target, by source.
struct Shaders {
    sources: SourceCache<()>,
    handles: HashMap<u64, (ShaderHandle, ShaderInterface)>,
}

impl Shaders {
    fn new(builtin: &str) -> Self {
        Self {
            sources: SourceCache::new(builtin),
            handles: HashMap::new(),
        }
    }

    /// Release the shaders none of `used` (each material's source) selects.
    fn retire<'a, B: RenderBackend>(
        &mut self,
        device: &mut RenderDevice<B>,
        used: impl Iterator<Item = Option<&'a Arc<str>>>,
    ) -> Result<()> {
        let live: HashSet<u64> = used.map(|s| self.sources.shared_id(s)).collect();
        let unused: Vec<u64> = self
            .handles
            .keys()
            .filter(|id| !live.contains(id))
            .copied()
            .collect();
        for id in unused {
            if let Some((handle, _)) = self.handles.remove(&id) {
                device.destroy(handle)?;
            }
        }
        let handles = &self.handles;
        self.sources.begin_pass(|id| handles.contains_key(&id));
        Ok(())
    }
}

/// Shader handles of the sprite materials in use.
pub(super) struct Materials2d {
    shaders: Shaders,
    lit_shaders: Shaders,
}

impl Default for Materials2d {
    fn default() -> Self {
        Self {
            shaders: Shaders::new(LIT_WGSL),
            lit_shaders: Shaders::new(SPRITE_LIT_WGSL),
        }
    }
}

impl Materials2d {
    /// The shader and uniforms drawing a lit sprite with `material`.
    ///
    /// # Errors
    ///
    /// Returns an error if the material is invalid, the device fails to create its shader,
    /// or the uniforms do not match it.
    pub fn lit_material<B: RenderBackend>(
        &mut self,
        device: &mut RenderDevice<B>,
        id: &str,
        material: &LitMaterialSnapshot2D,
        clip_from_world: Mat4,
        lighting: &SpriteLightingUniform,
    ) -> Result<(ShaderHandle, Vec<DrawUniform>)> {
        let key = self.lit_shaders.sources.shared_id(material.shader.as_ref());
        if let Entry::Vacant(slot) = self.lit_shaders.handles.entry(key) {
            material.material.validate()?;
            let source = material.shader.as_deref().unwrap_or(SPRITE_LIT_WGSL);
            let (composed, interface) = lit_interface(id, source)?;
            let shader =
                device.create_shader(ShaderResource::new(id, ShaderSource::wgsl(composed)))?;
            slot.insert((shader, interface));
        }
        let m = &material.material;
        let params = MaterialParams {
            tint: m.tint,
            unlit: m.unlit,
            metallic: m.metallic,
            roughness: m.roughness,
            normal_scale: m.normal_scale,
            glass: None,
            layers: None,
            subsurface: None,
            alpha_cutoff: None,
            emissive: [0.0; 3],
            occlusion_strength: 1.0,
            receive_shadows: false,
            cast_shadows: false,
            transparent: true,
        };
        let surface = SpriteMaterialUniforms::new(
            params,
            SpriteTextureMaps {
                normal: material.normal_texture.is_some(),
                metallic_roughness: material.metallic_roughness_texture.is_some(),
            },
        )?;
        let uniforms = vec![
            DrawUniform::from_pod(
                "clip from world",
                UniformSlot::new(0, 0),
                &clip_from_world.to_cols_array(),
            ),
            DrawUniform::from_pod("material", UniformSlot::new(2, 0), surface.material()),
            DrawUniform::from_pod("SpriteLit", UniformSlot::new(2, 1), lighting),
            DrawUniform::from_pod("maps", UniformSlot::new(2, 2), surface.maps()),
        ];
        let (shader, interface) = &self.lit_shaders.handles[&key];
        interface.check_uniforms(&uniforms)?;
        Ok((*shader, uniforms))
    }
    /// The shader and uniforms drawing a sprite with `material`.
    ///
    /// # Errors
    ///
    /// Returns an error if the material is invalid, its shader fails to compose or be
    /// created, or the uniforms do not match it.
    pub fn material<B: RenderBackend>(
        &mut self,
        device: &mut RenderDevice<B>,
        id: &str,
        material: &MaterialSnapshot,
        clip_from_world: Mat4,
    ) -> Result<(ShaderHandle, Vec<DrawUniform>)> {
        material.material.validate()?;
        let key = self.shaders.sources.shared_id(material.shader.as_ref());
        if let Entry::Vacant(slot) = self.shaders.handles.entry(key) {
            let source = material.shader.as_deref().unwrap_or(LIT_WGSL);
            let (composed, interface) = interface(id, source)?;
            let shader =
                device.create_shader(ShaderResource::new(id, ShaderSource::wgsl(composed)))?;
            slot.insert((shader, interface));
        }
        let (shader, interface) = &self.shaders.handles[&key];
        let values = uniforms(material, clip_from_world, interface)?;
        interface.check_uniforms(&values)?;
        Ok((*shader, values))
    }

    /// Release shaders no material of `materials` uses.
    ///
    /// # Errors
    ///
    /// Returns an error if the device fails to destroy a shader.
    pub fn retire<B: RenderBackend>(
        &mut self,
        device: &mut RenderDevice<B>,
        materials: &BTreeMap<String, MaterialSnapshot>,
    ) -> Result<()> {
        self.shaders
            .retire(device, materials.values().map(|m| m.shader.as_ref()))
    }

    /// Release lit shaders no material of `materials` uses.
    ///
    /// # Errors
    ///
    /// Returns an error if the device fails to destroy a shader.
    pub fn retire_lit<B: RenderBackend>(
        &mut self,
        device: &mut RenderDevice<B>,
        materials: &BTreeMap<String, LitMaterialSnapshot2D>,
    ) -> Result<()> {
        self.lit_shaders
            .retire(device, materials.values().map(|m| m.shader.as_ref()))
    }
}
