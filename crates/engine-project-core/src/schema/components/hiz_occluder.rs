//! The `HiZOccluder` component: its registration and schema.
use crate::rendering3d::HiZOccluder;
use crate::schema::docs::{closed, version};
use crate::{
    Result,
    schema::{Authored, ComponentDoc, Scene, SceneEntity},
};
use serde_json::json;

impl Authored for HiZOccluder {
    const RANK: u16 = 80;
    const ORDER: u16 = 170;
    fn doc() -> ComponentDoc {
        ComponentDoc {
            name: "HiZOccluder",
            description: "Explicit permission to consider this MeshRenderer as a current-frame Hi-Z depth writer. Native opacity and geometry budget checks may still reject it. Camera3D render_features must enable engine.hiz.visibility.",
            requires: &["MeshRenderer"],
            schema: closed(
                json!({"version":version(),"enabled":{"type":"boolean","default":true}}),
                &[],
            ),
            example: json!({"enabled":true}),
        }
    }
    fn check(&self, scene: &Scene, entity: &SceneEntity) -> Result<()> {
        self.validate()?;
        if entity.components.mesh_renderer.is_none() {
            return Err(scene.component_error(entity, "HiZOccluder needs a MeshRenderer"));
        }
        Ok(())
    }
}
