//! The `Collider2D` component.
use crate::schema::{
    docs::{closed, version},
    validate::finite,
};
use crate::{
    Result,
    schema::{Authored, ComponentDoc, Scene, SceneEntity},
};
use bevy_ecs::prelude::Component;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// The `Collider2D` component: an axis-aligned 2D box collider.
#[derive(Component, Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Collider2D {
    /// Component schema version; only 1 passes scene validation.
    #[serde(default = "one")]
    pub version: u32,
    /// Box width and height; positive, at most 1e6.
    pub size: [f32; 2],
    /// Offset of the box centre from the entity; each axis within 1e6 in magnitude.
    #[serde(default)]
    pub offset: [f32; 2],
    /// Whether the box is a trigger instead of a solid.
    #[serde(default)]
    pub trigger: bool,
    /// Collision layer bits; non-zero.
    #[serde(default = "one")]
    pub layer: u32,
    /// Mask of the layers this collider interacts with; non-zero.
    #[serde(default = "all_layers")]
    pub mask: u32,
}
fn one() -> u32 {
    1
}
fn all_layers() -> u32 {
    u32::MAX
}
impl Authored for Collider2D {
    const RANK: u16 = 120;
    const ORDER: u16 = 220;
    const REMOVED_WHEN_ABSENT: bool = false;
    fn doc() -> ComponentDoc {
        ComponentDoc {
            name: "Collider2D",
            description: "Axis-aligned 2D box collider; a trigger reports overlaps instead of \
                blocking. Requires Transform.",
            requires: &["Transform"],
            schema: closed(
                json!({"version": version(),
                    "size": {"type": "array", "items": {"type": "number", "exclusiveMinimum": 0, "maximum": 1_000_000},
                        "minItems": 2, "maxItems": 2, "description": "Box size [width, height]."},
                    "offset": {"type": "array", "items": {"type": "number", "minimum": -1_000_000, "maximum": 1_000_000},
                        "minItems": 2, "maxItems": 2, "default": [0, 0],
                        "description": "Box offset [x, y] from the entity position."},
                    "trigger": {"type": "boolean", "default": false},
                    "layer": {"type": "integer", "minimum": 1, "maximum": 4_294_967_295u64, "default": 1,
                        "description": "Collision layer bitmask; must be non-zero."},
                    "mask": {"type": "integer", "minimum": 1, "maximum": 4_294_967_295u64,
                        "default": 4_294_967_295u64,
                        "description": "Layers this collider interacts with (bitmask); non-zero."}}),
                &["size"],
            ),
            example: json!({"size": [1, 1]}),
        }
    }
    fn check(&self, scene: &Scene, entity: &SceneEntity) -> Result<()> {
        if entity.components.transform.is_none() {
            return Err(
                scene.component_error(entity, "SpriteRenderer and Collider2D require Transform")
            );
        }
        if self.version != 1
            || !finite(self.size)
            || self.size.iter().any(|n| *n <= 0.0 || *n > 1e6)
            || !finite(self.offset)
            || self.offset.iter().any(|n| n.abs() > 1e6)
            || self.layer == 0
            || self.mask == 0
        {
            return Err(scene.component_error(entity, "Invalid Collider2D"));
        }
        Ok(())
    }
}
