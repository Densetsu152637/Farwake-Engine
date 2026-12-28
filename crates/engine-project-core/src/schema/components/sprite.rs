//! The `SpriteRenderer` component.
use crate::schema::{
    docs::{closed, rectangle, version},
    identifier,
    validate::{finite, rectangle as inside_texture},
};
use crate::{
    Result,
    schema::{Authored, ComponentDoc, Scene, SceneEntity},
};
use bevy_ecs::prelude::Component;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// The `SpriteRenderer` component: a textured 2D quad, optionally animated.
#[derive(Component, Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SpriteRenderer {
    /// Component schema version; only 1 passes scene validation.
    #[serde(default = "one")]
    pub version: u32,
    /// ID of a `texture` asset, or `stream:<name>` for a texture stream registered at runtime
    /// (video, camera feeds). The sprite is not drawn while no stream has that name.
    pub texture: String,
    /// Width and height in world units; both positive.
    #[serde(default = "unit2")]
    pub size: [f32; 2],
    /// Pivot within the sprite, each axis in `0..=1`.
    #[serde(default = "half2")]
    pub pivot: [f32; 2],
    /// RGBA multiplier, each channel in `0..=1`.
    #[serde(default = "white")]
    pub tint: [f32; 4],
    /// Source rectangle `[x, y, width, height]` in texture pixels; the whole texture if absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<[u32; 4]>,
    /// Animation frames as texture rectangles `[x, y, width, height]` (at most 4096).
    #[serde(default)]
    pub frames: Vec<[u32; 4]>,
    /// Animation rate in frames per second, `0..=1000`.
    #[serde(default)]
    pub frames_per_second: f32,
    /// Whether the frame animation repeats (`loop` in documents).
    #[serde(default = "yes", rename = "loop")]
    pub looping: bool,
    /// Draw order layer.
    #[serde(default)]
    pub layer: i32,
    /// Whether the sprite is drawn.
    #[serde(default = "yes")]
    pub visible: bool,
}
impl Default for SpriteRenderer {
    fn default() -> Self {
        Self {
            version: 1,
            texture: String::new(),
            size: unit2(),
            pivot: half2(),
            tint: white(),
            source: None,
            frames: vec![],
            frames_per_second: 0.0,
            looping: true,
            layer: 0,
            visible: true,
        }
    }
}
fn one() -> u32 {
    1
}
fn yes() -> bool {
    true
}
fn unit2() -> [f32; 2] {
    [1.0; 2]
}
fn half2() -> [f32; 2] {
    [0.5; 2]
}
fn white() -> [f32; 4] {
    [1.0; 4]
}
impl Authored for SpriteRenderer {
    const RANK: u16 = 100;
    const ORDER: u16 = 200;
    const REMOVED_WHEN_ABSENT: bool = false;
    fn doc() -> ComponentDoc {
        ComponentDoc {
            name: "SpriteRenderer",
            description: "Draws a 2D sprite quad from a texture (whole texture, a source \
                rectangle, or an animation of frames). Requires Transform.",
            requires: &["Transform"],
            schema: closed(
                json!({"version": version(),
                    "texture": {"type": "string", "description": "Asset ID of kind `texture`, or stream:<name> for a texture stream registered natively at runtime (video, camera feeds); the sprite is not drawn while no stream has that name."},
                    "size": {"type": "array", "items": {"type": "number", "exclusiveMinimum": 0},
                        "minItems": 2, "maxItems": 2, "default": [1, 1],
                        "description": "Quad size [width, height] in world units; > 0."},
                    "pivot": {"type": "array", "items": {"type": "number", "minimum": 0, "maximum": 1},
                        "minItems": 2, "maxItems": 2, "default": [0.5, 0.5],
                        "description": "Pivot [x, y] in 0..1 within the quad."},
                    "tint": {"type": "array", "items": {"type": "number", "minimum": 0, "maximum": 1},
                        "minItems": 4, "maxItems": 4, "default": [1, 1, 1, 1],
                        "description": "RGBA multiplier, each 0..1."},
                    "source": rectangle("Optional source rectangle in the texture; defaults to the whole texture."),
                    "frames": {"type": "array", "items": rectangle("One animation frame."),
                        "maxItems": 4096, "default": [],
                        "description": "Animation frames; when non-empty they replace `source`."},
                    "framesPerSecond": {"type": "number", "minimum": 0, "maximum": 1000, "default": 0,
                        "description": "Animation speed; 0 shows the first frame."},
                    "loop": {"type": "boolean", "default": true,
                        "description": "Whether the animation repeats."},
                    "layer": {"type": "integer", "default": 0,
                        "description": "Draw order; higher layers draw on top."},
                    "visible": {"type": "boolean", "default": true}}),
                &["texture"],
            ),
            example: json!({"texture": "asset:player-texture", "size": [1, 1]}),
        }
    }
    fn check(&self, scene: &Scene, entity: &SceneEntity) -> Result<()> {
        if entity.components.transform.is_none() {
            return Err(
                scene.component_error(entity, "SpriteRenderer and Collider2D require Transform")
            );
        }
        if self.version != 1
            || !identifier(&self.texture)
            || !finite(self.size)
            || self.size.iter().any(|n| *n <= 0.0)
            || !finite(self.pivot)
            || self.pivot.iter().any(|n| !(0.0..=1.0).contains(n))
            || !finite(self.tint)
            || self.tint.iter().any(|n| !(0.0..=1.0).contains(n))
            || self.frames.len() > 4096
            || self.source.is_some_and(|r| !inside_texture(r))
            || self.frames.iter().any(|r| !inside_texture(*r))
            || !self.frames_per_second.is_finite()
            || !(0.0..=1000.0).contains(&self.frames_per_second)
        {
            return Err(scene.component_error(entity, "Invalid SpriteRenderer"));
        }
        Ok(())
    }
}
