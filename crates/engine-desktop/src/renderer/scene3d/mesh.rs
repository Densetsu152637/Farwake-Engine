//! CPU checks of a frame's 3D meshes and the vertex data of a mesh.

use super::material::{lightmap_binding, material_params};
use crate::error::{Context, Result, ensure};
use crate::renderer::shader_checks::TargetChecks;
use engine_project::content::Mesh;
use engine_project::rendering3d::SceneRenderFrame;
use engine_render_pipeline::{EngineVertex, MaterialTarget, compose_material, validate_params};
use glam::Mat4;
use std::collections::HashSet;
use std::sync::Arc;

/// CPU checks of a frame's 3D meshes (transforms, material values, material
/// shaders against the contract) without a GPU. Mesh and texture data are
/// checked by the sprite renderer's frame validation.
pub(in crate::renderer) fn validate_meshes(
    frame: &SceneRenderFrame,
    checks: &mut TargetChecks,
) -> Result<()> {
    if frame.meshes.is_empty() {
        return Ok(());
    }
    let camera = frame
        .camera3d
        .as_ref()
        .context("3D meshes require an active Camera3D")?;
    camera.camera.validate()?;
    // Sources already checked for this frame, by allocation.
    let mut checked = HashSet::new();
    for draw in &frame.meshes {
        let model = Mat4::from_cols_array_2d(&draw.model);
        ensure!(
            model.is_finite() && model.determinant().abs() > 1e-8,
            "nonfinite model transform"
        );
        draw.material.validate()?;
        validate_params(&material_params(draw))?;
        if let Some(lightmap) = &draw.lightmap {
            lightmap_binding(lightmap).with_context(|| format!("lightmap of mesh {}", draw.id))?;
            ensure!(
                draw.shader.is_none(),
                "mesh {}: lightmaps apply only to the built-in lit shader",
                draw.id
            );
            ensure!(
                frame.indirect.is_some(),
                "mesh {}: a lightmap needs Camera3D.lighting.indirect",
                draw.id
            );
        }
        let allocation = draw.shader.as_ref().map(|s| Arc::as_ptr(s).cast::<u8>());
        if checked.insert(allocation) {
            checks
                .check("", draw.shader.as_ref(), |source| {
                    compose_material(source, MaterialTarget::Mesh)?;
                    Ok(())
                })
                .map_err(crate::error::Error::into_source)
                .with_context(|| format!("material shader of mesh {}", draw.id))?;
        }
    }
    Ok(())
}

pub(super) fn engine_vertices(mesh: &Mesh) -> Vec<EngineVertex> {
    mesh.vertices
        .iter()
        .enumerate()
        .map(|(index, v)| EngineVertex {
            position: v.position,
            uv: v.uv,
            color: v.color,
            normal: mesh.normals.get(index).copied().unwrap_or([0.0; 3]),
        })
        .collect()
}
