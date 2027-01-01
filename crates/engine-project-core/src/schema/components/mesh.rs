//! The `MeshRenderer` component.
use crate::schema::{
    docs::{closed, version},
    identifier,
};
use crate::{
    Result,
    schema::{Authored, ComponentDoc, Scene, SceneEntity},
};
use bevy_ecs::prelude::Component;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// The `MeshRenderer` component: the mesh an entity is drawn with.
#[derive(Component, Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MeshRenderer {
    /// Component schema version; only 1 passes scene validation.
    #[serde(default = "one")]
    pub version: u32,
    /// ID of a `mesh` asset.
    pub mesh: String,
    /// ID of a `texture` asset, if the mesh is textured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture: Option<String>,
}
fn one() -> u32 {
    1
}
impl Authored for MeshRenderer {
    const RANK: u16 = 60;
    const ORDER: u16 = 150;
    const REMOVED_WHEN_ABSENT: bool = false;
    fn doc() -> ComponentDoc {
        ComponentDoc {
            name: "MeshRenderer",
            description: "Draws a triangle mesh, optionally textured.",
            requires: &[],
            schema: closed(
                json!({"version": version(),
                    "mesh": {"type": "string", "description": "Asset ID of kind `mesh`."},
                    "texture": {"type": "string", "description":
                        "Optional asset ID of kind `texture`."}}),
                &["mesh"],
            ),
            example: json!({"mesh": "asset:player-mesh", "texture": "asset:player-texture"}),
        }
    }
    fn check(&self, scene: &Scene, entity: &SceneEntity) -> Result<()> {
        if self.version != 1
            || !identifier(&self.mesh)
            || self.texture.as_ref().is_some_and(|s| !identifier(s))
        {
            return Err(scene.component_error(entity, "Invalid MeshRenderer"));
        }
        Ok(())
    }
}
