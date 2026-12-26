//! Validate exactly the subset the path material and light tables can represent.
use super::super::scene3d;
use crate::error::{Error, Result, ensure};
use engine_project::rendering3d::{
    Camera3D, FrameGenerationMode, GlassQuality, MeshDraw3D, Projection3D, SceneRenderFrame,
    UpscalerMode,
};
use engine_render_pipeline::LightShape;
use engine_render_rt::{
    MAX_RT_MATERIALS,
    transport::{MAX_LIGHTS, PathLight, PathMaterial, PathTexture},
};

/// Scene features that supply their own geometry do not appear in frame.meshes.
pub(super) fn supported_world(world: Option<&engine_core::bevy_ecs::world::World>) -> Result<()> {
    use engine_project::world::{
        foliage::FoliageRenderSet, terrain::TerrainRenderSet, water::WaterRenderSet,
    };
    let Some(world) = world else { return Ok(()) };
    let landscape = world
        .get_resource::<TerrainRenderSet>()
        .is_some_and(|s| !s.items.is_empty())
        || world
            .get_resource::<FoliageRenderSet>()
            .is_some_and(|s| !s.items.is_empty())
        || world
            .get_resource::<WaterRenderSet>()
            .is_some_and(|s| !s.items.is_empty());
    ensure!(
        !landscape,
        "Path tracing does not support GPU terrain, foliage or water"
    );
    if let Some(physics) = world.get_resource::<engine_physics_render::PhysicsRenderExtract>() {
        ensure!(
            physics.data.cloths.is_empty()
                && physics.data.soft_bodies.is_empty()
                && physics.data.fluids.is_empty()
                && physics.debug.is_empty()
                && physics.fragments.is_empty(),
            "Path tracing does not support physics render features"
        );
    }
    Ok(())
}

pub(super) fn supported(frame: &SceneRenderFrame, c: &Camera3D) -> Result<()> {
    c.validate()?;
    ensure!(
        matches!(c.projection, Projection3D::Perspective { .. }),
        "Path tracing requires a perspective camera"
    );
    ensure!(
        c.frame_generation.mode == FrameGenerationMode::Off
            && c.upscaler.mode == UpscalerMode::None,
        "Path tracing cannot share the upscaler or frame generator"
    );
    ensure!(
        c.depth_of_field.is_none()
            && c.motion_blur.is_none()
            && c.screen_space_reflections.is_none()
            && c.atmosphere.is_none()
            && c.fog.is_none()
            && c.clouds.is_none()
            && c.weather.is_none()
            && c.decals.is_empty()
            && frame.fog_volumes.is_empty()
            && c.render_features.is_empty(),
        "Path tracing does not support depth effects, weather, decals or render feature overrides"
    );
    ensure!(
        frame.indirect.is_none()
            && c.lighting.indirect.is_none()
            && frame.mesh_options.is_empty()
            && !frame
                .mesh_motion
                .values()
                .any(|m| m.motion.displaced.is_some()),
        "Path tracing does not support baked lighting, custom LOD or displaced meshes"
    );
    ensure!(
        (1..=MAX_RT_MATERIALS).contains(&frame.meshes.len()) && frame.lights.len() <= MAX_LIGHTS,
        "Path tracing requires 1..65536 meshes and at most 32 lights"
    );
    for draw in &frame.meshes {
        draw.material.validate()?;
        if let Some(reason) = unsupported(draw) {
            return Err(Error::Invalid(format!(
                "Path tracing cannot render {reason} on {}",
                draw.id
            )));
        }
    }
    Ok(())
}

fn unsupported(d: &MeshDraw3D) -> Option<&'static str> {
    let m = &d.material;
    if d.shader.is_some() || m.shader.is_some() || d.lightmap.is_some() || m.unlit {
        return Some("custom, baked or unlit shading");
    }
    if m.layers.is_some() || m.subsurface.is_some() || !m.cast_shadows || !m.receive_shadows {
        return Some("layered, subsurface or shadow-exempt materials");
    }
    if m.metallic_roughness_texture.is_some()
        || m.normal_texture.is_some()
        || m.emissive_texture.is_some()
        || m.occlusion_texture.is_some()
        || d.normal_texture.is_some()
        || d.metallic_roughness_texture.is_some()
        || d.emissive_texture.is_some()
        || d.occlusion_texture.is_some()
    {
        return Some("auxiliary texture maps");
    }
    if m.texture.is_some() && d.texture.is_none() {
        return Some("a missing base texture");
    }
    if m.transparent
        && !m
            .glass
            .is_some_and(|g| g.quality == GlassQuality::Refract && g.transmission > 0.)
    {
        return Some("ordinary alpha blending");
    }
    None
}

fn material<'a>(draw: &'a MeshDraw3D, uvs: &'a [[f32; 2]]) -> PathMaterial<'a> {
    let m = &draw.material;
    let glass = m.glass.unwrap_or_default();
    let mut base_color = m.tint;
    if glass.transmission > 0. {
        for (v, absorption) in base_color.iter_mut().zip(glass.absorption) {
            *v *= (-absorption * glass.thickness).exp();
        }
    }
    PathMaterial {
        base_color,
        emission: m.emissive,
        metallic: m.metallic,
        roughness: m.roughness,
        transmission: glass.transmission,
        ior: glass.ior,
        alpha_cutoff: m.alpha_cutoff.unwrap_or(0.),
        texture: draw.texture.as_ref().map(|t| PathTexture {
            width: t.width,
            height: t.height,
            rgba8: &t.pixels,
            uvs,
        }),
    }
}

pub(super) fn with_tables<T>(
    frame: &SceneRenderFrame,
    upload: impl FnOnce(&[PathMaterial<'_>], &[PathLight]) -> Result<T>,
) -> Result<T> {
    let lights = scene3d::light_list(frame)?
        .lights
        .iter()
        .map(|l| {
            let direction = l.direction.to_array();
            let position = l.position.to_array();
            let intensity = (l.color * l.intensity).to_array();
            let range = l.range;
            Ok(match l.shape {
                LightShape::Directional => PathLight::Directional {
                    direction,
                    irradiance: intensity,
                },
                LightShape::Point => PathLight::Point {
                    position,
                    range,
                    intensity,
                },
                LightShape::Spot {
                    inner_angle,
                    outer_angle,
                } => PathLight::Spot {
                    position,
                    direction,
                    range,
                    intensity,
                    inner_cos: inner_angle.cos(),
                    outer_cos: outer_angle.cos(),
                },
                LightShape::Area { .. } => {
                    return Err(Error::Invalid(
                        "Path tracing does not support area lights".into(),
                    ));
                }
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let mut uvs = std::collections::HashMap::new();
    for d in frame.meshes.iter().filter(|d| d.texture.is_some()) {
        uvs.entry(std::sync::Arc::as_ptr(&d.mesh))
            .or_insert_with(|| d.mesh.vertices.iter().map(|v| v.uv).collect::<Vec<_>>());
    }
    let materials = frame
        .meshes
        .iter()
        .map(|d| {
            material(
                d,
                uvs.get(&std::sync::Arc::as_ptr(&d.mesh))
                    .map_or(&[], Vec::as_slice),
            )
        })
        .collect::<Vec<_>>();
    upload(&materials, &lights)
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_project::{content::Mesh, rendering3d::MeshMaterial};

    #[test]
    fn camera_paths_report_unsupported_materials_instead_of_ignoring_them() {
        let mut draw = MeshDraw3D {
            id: "panel".into(),
            mesh: std::sync::Arc::new(Mesh::default()),
            texture: None,
            metallic_roughness_texture: None,
            normal_texture: None,
            emissive_texture: None,
            occlusion_texture: None,
            model: glam::Mat4::IDENTITY.to_cols_array_2d(),
            material: MeshMaterial::default(),
            shader: None,
            lightmap: None,
        };
        assert_eq!(unsupported(&draw), None);
        draw.material.normal_texture = Some("normals".into());
        assert_eq!(unsupported(&draw), Some("auxiliary texture maps"));
        draw.material.normal_texture = None;
        draw.material.transparent = true;
        assert_eq!(unsupported(&draw), Some("ordinary alpha blending"));
        draw.material.glass = Some(engine_project::rendering3d::Glass {
            transmission: 1.,
            ..Default::default()
        });
        assert_eq!(unsupported(&draw), None);
    }
}
