//! The `Camera2D` component. The one-camera and follow rules are scene rules in `validate.rs`.
use crate::schema::{
    docs::{closed, vector, version},
    validate::finite,
};
use crate::{
    Result,
    schema::{Authored, ComponentDoc, Scene, SceneEntity},
};
use bevy_ecs::prelude::Component;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// The `Camera2D` component: the 2D view. A scene holds at most one.
#[derive(Component, Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Camera2D {
    /// Component schema version; only 1 passes scene validation.
    #[serde(default = "one")]
    pub version: u32,
    /// Logical resolution in pixels, each axis in `1..=8192`.
    #[serde(default = "logical_size")]
    pub logical_size: [u32; 2],
    /// Logical pixels per world unit; positive.
    #[serde(default = "ppu")]
    pub pixels_per_unit: f32,
    /// World position the camera looks at.
    #[serde(default)]
    pub center: [f32; 2],
    /// ID of a transformed entity of the same scene that the camera follows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow: Option<String>,
    /// Whether rendering snaps to the logical pixel grid.
    #[serde(default = "yes")]
    pub pixel_snap: bool,
}
impl Default for Camera2D {
    fn default() -> Self {
        Self {
            version: 1,
            logical_size: logical_size(),
            pixels_per_unit: ppu(),
            center: [0.0; 2],
            follow: None,
            pixel_snap: true,
        }
    }
}
fn one() -> u32 {
    1
}
fn yes() -> bool {
    true
}
fn logical_size() -> [u32; 2] {
    [320, 180]
}
fn ppu() -> f32 {
    16.0
}
impl Authored for Camera2D {
    const RANK: u16 = 110;
    const ORDER: u16 = 210;
    const REMOVED_WHEN_ABSENT: bool = false;
    fn doc() -> ComponentDoc {
        ComponentDoc {
            name: "Camera2D",
            description: "The scene's 2D camera. At most one per scene. `follow` makes the \
                camera track another entity (which must have a Transform).",
            requires: &[],
            schema: closed(
                json!({"version": version(),
                    "logicalSize": {"type": "array", "items": {"type": "integer", "minimum": 1, "maximum": 8192},
                        "minItems": 2, "maxItems": 2, "default": [320, 180],
                        "description": "Logical resolution [width, height] in pixels."},
                    "pixelsPerUnit": {"type": "number", "exclusiveMinimum": 0, "default": 16,
                        "description": "Pixels per world unit."},
                    "center": vector(2, "Camera centre [x, y] in world units (ignored while following).",
                        Some(json!([0, 0]))),
                    "follow": {"type": "string", "description":
                        "Optional entity ID to follow; that entity must have a Transform."},
                    "pixelSnap": {"type": "boolean", "default": true,
                        "description": "Snap sprites to whole pixels."}}),
                &[],
            ),
            example: json!({"logicalSize": [320, 180], "pixelsPerUnit": 16}),
        }
    }
    fn check(&self, scene: &Scene, entity: &SceneEntity) -> Result<()> {
        if self.version != 1
            || self.logical_size.iter().any(|n| *n == 0 || *n > 8192)
            || !self.pixels_per_unit.is_finite()
            || self.pixels_per_unit <= 0.0
            || !finite(self.center)
        {
            return Err(scene.component_error(entity, "Invalid Camera2D"));
        }
        Ok(())
    }
}
