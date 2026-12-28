//! The `MeshLods` component: its registration and schema.
use crate::rendering3d::MeshLods;
use crate::schema::{
    docs::{closed, version},
    identifier,
};
use crate::{
    Result,
    schema::{Authored, ComponentDoc, Scene, SceneEntity},
};
use serde_json::json;

impl Authored for MeshLods {
    const RANK: u16 = 70;
    const ORDER: u16 = 160;
    fn doc() -> ComponentDoc {
        ComponentDoc {
            name: "MeshLods",
            description: "Additional mesh assets, finest to coarsest, selected per camera with screen-height thresholds and hysteresis. MeshRenderer.mesh is level zero. Shadows use level zero by default. The shadow_bias setting allows up to seven coarser levels, capped at the level drawn for that camera.",
            requires: &["MeshRenderer"],
            schema: closed(
                json!({"version":version(),
                    "meshes":{"type":"array","maxItems":7,"items":{"type":"string","minLength":1},"default":[]},
                    "thresholds":{"type":"array","minItems":1,"maxItems":8,"items":{"type":"number","exclusiveMinimum":0,"maximum":1},"default":[1.0]},
                    "hysteresis":{"type":"number","minimum":0,"exclusiveMaximum":1,"default":0.1},
                    "shadow_bias":{"type":"integer","minimum":0,"maximum":7,"default":0,"description":"Levels coarser than level zero a shadow caster may be; 0 keeps level zero. A caster is never coarser than the level its camera draws."}}),
                &[],
            ),
            example: json!({"meshes":["asset:player-mesh-low"],"thresholds":[0.4,0.05],"hysteresis":0.1}),
        }
    }
    fn check(&self, scene: &Scene, entity: &SceneEntity) -> Result<()> {
        self.validate()?;
        if entity.components.mesh_renderer.is_none()
            || self.meshes.iter().any(|mesh| !identifier(mesh))
        {
            return Err(scene.component_error(
                entity,
                "MeshLods needs a MeshRenderer and valid mesh asset IDs",
            ));
        }
        Ok(())
    }
}
