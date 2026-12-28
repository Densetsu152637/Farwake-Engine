//! Authored material values and lightmaps to pipeline parameters.

use crate::error::Result;
use engine_project::rendering3d::{MeshDraw3D, MeshLightmap};
use engine_render_pipeline::{
    MaterialParams,
    indirect::{LightmapBinding, LightmapMode},
};

pub(crate) fn material_params(draw: &MeshDraw3D) -> MaterialParams {
    let m = &draw.material;
    MaterialParams {
        tint: m.tint,
        unlit: m.unlit,
        metallic: m.metallic,
        roughness: m.roughness,
        normal_scale: m.normal_scale,
        glass: m.glass.map(|g| engine_render_pipeline::Glass {
            transmission: g.transmission,
            ior: g.ior,
            thickness: g.thickness,
            absorption: g.absorption,
            quality: match g.quality {
                engine_project::rendering3d::GlassQuality::Blend => {
                    engine_render_pipeline::GlassQuality::Blend
                }
                engine_project::rendering3d::GlassQuality::Refract => {
                    engine_render_pipeline::GlassQuality::Refract
                }
            },
        }),
        layers: m.layers.map(|l| engine_render_pipeline::MaterialLayers {
            clear_coat: l.clear_coat,
            coat_roughness: l.coat_roughness,
            sheen: l.sheen,
            sheen_tint: l.sheen_tint,
        }),
        subsurface: m.subsurface.map(|s| engine_render_pipeline::Subsurface {
            distance: s.distance,
            strength: s.strength,
            tint: s.tint,
            thickness: s.thickness,
            thickness_from_red: s.thickness_from_red,
            quality: match s.quality {
                engine_project::rendering3d::SubsurfaceQuality::Low => {
                    engine_render_pipeline::SubsurfaceQuality::Low
                }
                engine_project::rendering3d::SubsurfaceQuality::Geometry => {
                    engine_render_pipeline::SubsurfaceQuality::Geometry
                }
                engine_project::rendering3d::SubsurfaceQuality::High => {
                    engine_render_pipeline::SubsurfaceQuality::High
                }
            },
        }),
        receive_shadows: m.receive_shadows,
        cast_shadows: m.cast_shadows,
        transparent: m.transparent,
        alpha_cutoff: m.alpha_cutoff,
        emissive: m.emissive,
        occlusion_strength: m.occlusion_strength,
    }
}

/// The pipeline binding of an authored `MeshLightmap` (revalidated natively).
pub(super) fn lightmap_binding(lightmap: &MeshLightmap) -> Result<LightmapBinding> {
    Ok(LightmapBinding::new(
        lightmap.lightmap,
        lightmap.scale,
        lightmap.offset,
        match lightmap.mode {
            engine_project::rendering3d::LightmapMode::Replace => LightmapMode::Replace,
            engine_project::rendering3d::LightmapMode::Add => LightmapMode::Add,
        },
    )?)
}
