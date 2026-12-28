//! Mesh extraction rules: which meshes the 3D pass draws, their culling boxes and their
//! lightmap bindings. The retained records themselves are in `runtime/retained.rs`.
use super::*;
use crate::runtime::cull::{self, Aabb};

/// Whether the 3D pass draws the mesh of `entity`; the meshes it does not draw, when it runs at
/// all, stay in the 2D layer or do not draw.
/// `lit_2d` tells whether the frame has 2D lighting: generated tilemap chunks whose owner is lit
/// draw through the 2D lit pass instead. With a fragment renderer installed a fractured
/// destructible draws only through its fragments (children carry their own `MeshRenderer` and
/// still draw); without one nothing draws the fragments, so the intact mesh stays visible.
pub(in crate::runtime) fn is_drawn_mesh(
    world: &World,
    entity: &EntityRef,
    lit_2d: bool,
    fragments_drawn: bool,
) -> bool {
    if !entity.contains::<MeshRenderer>() {
        return false;
    }
    if fragments_drawn && entity.contains::<crate::simulation::physics::Fractured>() {
        return false;
    }
    if !entity.contains::<Transform>() {
        return false;
    }
    let lit_chunk = entity
        .get::<crate::world::tilemap::TileChunkRender>()
        .is_some_and(|chunk| {
            world
                .get::<crate::lighting2d::SpriteLighting2D>(chunk.owner)
                .is_some_and(|lighting| lighting.enabled)
        });
    !(lit_chunk && lit_2d)
}

/// Validates one authored lightmap binding against its mesh and the camera's
/// indirect asset, so a bad binding is a named extraction error rather than a
/// renderer failure. `custom_shader` draws are rejected: only the built-in lit
/// shader samples lightmaps.
pub(in crate::runtime) fn check_lightmap<'a>(
    id: &str,
    binding: &'a MeshLightmap,
    mesh: &crate::content::Mesh,
    custom_shader: bool,
    indirect: Option<&crate::indirect::IndirectAsset>,
) -> Result<&'a MeshLightmap> {
    binding
        .validate()
        .map_err(|e| Error::new("render.lightmap.invalid", format!("{id}: {e}")))?;
    if custom_shader {
        return Err(Error::new(
            "render.lightmap.shader",
            format!(
                "{id}: lightmaps apply only to the built-in lit shader, not MeshMaterial.shader"
            ),
        ));
    }
    let asset = indirect.ok_or_else(|| {
        Error::new(
            "render.lightmap.indirect",
            format!("{id}: MeshLightmap needs Camera3D.lighting.indirect to name an asset with lightmaps"),
        )
    })?;
    if binding.lightmap >= asset.lightmaps.len() {
        return Err(Error::new(
            "render.lightmap.indirect",
            format!(
                "{id}: lightmap {} is missing; the indirect asset holds {}",
                binding.lightmap,
                asset.lightmaps.len()
            ),
        ));
    }
    if mesh.uv2.is_empty() {
        return Err(Error::new(
            "render.lightmap.uv2",
            format!("{id}: the mesh has no second UV set (UV2) to address a lightmap"),
        ));
    }
    Ok(binding)
}

impl Runtime {
    /// The local box of an entity's mesh, with the boxes of its authored `MeshLods` levels.
    /// `None` when any of them has no finite vertex (the entity is then not culled).
    pub(in crate::runtime) fn local_bounds(
        &self,
        bounds: &mut cull::MeshBounds,
        entity: &EntityRef,
        mesh: &Arc<Mesh>,
    ) -> Option<Aabb> {
        let mut local = bounds.of(mesh)?;
        if !entity.contains::<crate::GeometryOverride>()
            && let Some(lods) = entity.get::<MeshLods>()
        {
            for id in &lods.meshes {
                local = local.union(bounds.of(self.content.meshes.get(id)?)?);
            }
        }
        Some(local)
    }
}
