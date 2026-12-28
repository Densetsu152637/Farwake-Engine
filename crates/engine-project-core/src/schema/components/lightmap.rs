//! The `MeshLightmap` and `LightmapStatic` components: their registrations and schemas.
use crate::rendering3d::{LightBake, LightmapStatic, MeshLightmap};
use crate::schema::docs::{closed, version};
use crate::{
    Result,
    schema::{Authored, ComponentDoc, Scene, SceneEntity},
};
use serde_json::json;

impl Authored for MeshLightmap {
    const RANK: u16 = 90;
    const ORDER: u16 = 180;
    fn doc() -> ComponentDoc {
        ComponentDoc {
            name: "MeshLightmap",
            description: "Samples a supplied lightmap of the active Camera3D's indirect asset with the mesh's second UV set (glTF TEXCOORD_1): uv = uv2 * scale + offset, so entities sharing one mesh can address different atlas regions. mode `replace` makes the lightmap the diffuse indirect term, `add` adds it to the probe or ambient diffuse; specular IBL is unchanged. The mesh and every MeshLods level need UV2; custom MeshMaterial.shader is rejected. Supplied data only: nothing is baked.",
            requires: &["MeshRenderer"],
            schema: closed(
                json!({"version":version(),
                    "lightmap":{"type":"integer","minimum":0,"maximum":7,"default":0,"description":"Index into the indirect asset's `lightmaps`."},
                    "scale":{"type":"array","items":{"type":"number","minimum":0.0000152590219,"maximum":1},"minItems":2,"maxItems":2,"default":[1,1]},
                    "offset":{"type":"array","items":{"type":"number","minimum":0,"maximum":1},"minItems":2,"maxItems":2,"default":[0,0],"description":"offset + scale must not exceed 1 on either axis."},
                    "mode":{"enum":["replace","add"],"default":"replace"}}),
                &[],
            ),
            example: json!({"lightmap":0,"scale":[0.5,0.5],"offset":[0.5,0],"mode":"replace"}),
        }
    }
    fn check(&self, scene: &Scene, entity: &SceneEntity) -> Result<()> {
        self.validate()?;
        if entity.components.mesh_renderer.is_none() {
            return Err(scene.component_error(entity, "MeshLightmap needs a MeshRenderer"));
        }
        Ok(())
    }
}

impl Authored for LightmapStatic {
    const RANK: u16 = 220;
    const ORDER: u16 = 190;
    fn doc() -> ComponentDoc {
        lightmap_static_doc()
    }
    fn check(&self, scene: &Scene, entity: &SceneEntity) -> Result<()> {
        self.validate()?;
        let c = &entity.components;
        let has_light = c.directional_light.is_some()
            || c.point_light.is_some()
            || c.spot_light.is_some()
            || c.area_light.is_some();
        if c.mesh_renderer.is_some() {
            if !has_light && self.bake == LightBake::All {
                return Err(scene.component_error(entity, "LightmapStatic bake all needs a light"));
            }
            return Ok(());
        }
        if !has_light {
            return Err(scene.component_error(
                entity,
                "LightmapStatic needs a MeshRenderer or a light on the same entity",
            ));
        }
        if !self.has_mesh_defaults() {
            return Err(scene.component_error(
                entity,
                "LightmapStatic density, receive and side need a MeshRenderer; leave them out on a light",
            ));
        }
        Ok(())
    }
}

/// Documentation of `LightmapStatic`. `requires` cannot say "a mesh or a light", so the
/// description and [`SCENE_RULES`](crate::schema::SCENE_RULES) do.
fn lightmap_static_doc() -> ComponentDoc {
    ComponentDoc {
        name: "LightmapStatic",
        description: "Marks the entity's mesh or light as static for lightmap baking. Authoring \
            data for `engine project lightmaps`. MeshLightmap \
            binds a map that already exists. Requires a MeshRenderer or a light \
            (DirectionalLight, PointLight, SpotLight or AreaLight) on the same entity. density, \
            receive and side describe the mesh and must keep their defaults on a light without \
            a MeshRenderer.",
        requires: &[],
        schema: closed(
            json!({"version": version(),
                "bake": {"type": "string", "enum": ["indirect", "all"], "default": "indirect",
                    "description": "For lights, all includes direct diffuse light and disables the live light after publishing. Dynamic objects lose this light."},
                "density": {"type": "number", "minimum": 0.01, "maximum": 100, "default": 1.0,
                    "description": "Multiplier on the texels per metre that a bake gives this mesh."},
                "receive": {"type": "boolean", "default": true,
                    "description": "Whether the mesh gets a lightmap region of its own; without one it still blocks and reflects light for the others."},
                "side": {"type": "string", "enum": ["front", "back"], "default": "front",
                    "description": "Side of the surface whose light the region holds: front is the side the normals point to (the winding's front without normals), back the opposite one, for example the inside of a room whose normals point out."}}),
            &[],
        ),
        example: json!({"density": 2.0}),
    }
}
