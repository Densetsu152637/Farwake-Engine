//! The `Transform` component.
use crate::schema::docs::{closed, vector, version};
use crate::{
    Result,
    schema::{Authored, ComponentDoc, Scene, SceneEntity},
};
use bevy_ecs::prelude::Component;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// The `Transform` component: an entity's local position, rotation and scale.
#[derive(Component, Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Transform {
    /// Component schema version; only 1 passes scene validation.
    #[serde(default = "one")]
    pub version: u32,
    /// Position relative to the parent, or to the world without one.
    pub position: [f32; 3],
    /// Rotation quaternion `[x, y, z, w]`; the identity when omitted.
    #[serde(
        default = "identity_rotation",
        skip_serializing_if = "is_identity_rotation"
    )]
    pub rotation: [f32; 4],
    /// Per-axis scale; `[1, 1, 1]` when omitted.
    #[serde(default = "unit_scale", skip_serializing_if = "is_unit_scale")]
    pub scale: [f32; 3],
}
fn identity_rotation() -> [f32; 4] {
    [0.0, 0.0, 0.0, 1.0]
}
fn is_identity_rotation(value: &[f32; 4]) -> bool {
    *value == identity_rotation()
}
fn is_unit_scale(value: &[f32; 3]) -> bool {
    *value == unit_scale()
}
fn unit_scale() -> [f32; 3] {
    [1.0; 3]
}
impl Default for Transform {
    fn default() -> Self {
        Self {
            version: 1,
            position: [0.0; 3],
            rotation: identity_rotation(),
            scale: unit_scale(),
        }
    }
}
fn one() -> u32 {
    1
}
impl Authored for Transform {
    const RANK: u16 = 40;
    const ORDER: u16 = 120;
    const REMOVED_WHEN_ABSENT: bool = false;
    fn doc() -> ComponentDoc {
        ComponentDoc {
            name: "Transform",
            description: "Local translation, quaternion rotation and scale (x right, y up, z depth).",
            requires: &[],
            schema: closed(
                json!({"version": version(),
                    "position": vector(3, "Local position [x, y, z]; all finite.", None), "rotation": vector(4, "Quaternion XYZW.", Some(json!([0,0,0,1]))), "scale": vector(3, "Local nonzero scale.", Some(json!([1,1,1])))}),
                &["position"],
            ),
            example: json!({"position": [0, 0, 0]}),
        }
    }
    fn check(&self, scene: &Scene, entity: &SceneEntity) -> Result<()> {
        if self.version != 1 || crate::transforms::local_matrix(self).is_err() {
            return Err(scene.component_error(entity, "Invalid Transform"));
        }
        Ok(())
    }
}

pub(super) fn check_2d_requirement(scene: &Scene, entity: &SceneEntity) -> Result<()> {
    let components = &entity.components;
    if components.transform.is_none()
        && (components.sprite_renderer.is_some() || components.collider_2d.is_some())
    {
        return Err(
            scene.component_error(entity, "SpriteRenderer and Collider2D require Transform")
        );
    }
    Ok(())
}
