//! Shared built-in authoring component documentation: the document type, the schema helpers
//! the component modules share, and the scene rules.
use serde_json::{Value, json};
/// Documentation for one authored component type.
pub struct ComponentDoc {
    /// The component's key in an entity's `components` object.
    pub name: &'static str,
    /// What the component does.
    pub description: &'static str,
    /// Components that must also be present on the entity.
    pub requires: &'static [&'static str],
    /// JSON Schema of the component value.
    pub schema: Value,
    /// A valid minimal value.
    pub example: Value,
}

pub(super) fn version() -> Value {
    json!({"type": "integer", "const": 1, "default": 1,
        "description": "Component schema version. Only 1 exists; may be omitted."})
}

pub(super) fn vector(len: usize, description: &str, default: Option<Value>) -> Value {
    let mut schema = json!({"type": "array", "items": {"type": "number"},
        "minItems": len, "maxItems": len, "description": description});
    if let Some(default) = default {
        schema["default"] = default;
    }
    schema
}

pub(super) fn rectangle(description: &str) -> Value {
    json!({"type": "array", "items": {"type": "integer", "minimum": 0},
        "minItems": 4, "maxItems": 4,
        "description": format!("{description} Pixel rectangle [x, y, width, height]; \
            width and height > 0 and x+width, y+height <= 8192.")})
}

pub(super) fn closed(properties: Value, required: &[&str]) -> Value {
    json!({"type": "object", "properties": properties, "required": required,
        "additionalProperties": false})
}

/// All authored component documents.
///
/// # Panics
/// Only if a built-in default value of a component descriptor failed to serialize, a programming
/// error.
pub fn component_docs() -> Vec<ComponentDoc> {
    super::components::docs()
}

/// The cross-component rules scene validation applies, in prose.
pub const SCENE_RULES: [&str; 8] = [
    "Entity `id` is the stable authored identifier: unique within the scene, 1-256 characters, no control characters. It cannot be changed after creation.",
    "A scene may contain at most one Camera2D.",
    "SpriteRenderer, Collider2D, Camera3D, PointLight, SpotLight, AreaLight and FogVolume require a Transform on the same entity.",
    "Camera2D.follow must name an entity that has a Transform.",
    "Asset references (Script.asset, MeshRenderer.mesh/texture, MeshLods.meshes, SpriteRenderer.texture, MeshMaterial.shader/texture/normal_texture/metallic_roughness_texture/emissive_texture/occlusion_texture, Camera3D.lighting.indirect, ParticleEmitter.texture) must be catalog asset IDs of the right kind; MeshMaterial.shader also accepts a graph asset with document kind material, and SpriteRenderer.texture and MeshMaterial.texture also accept stream:<name>.",
    "A scene may contain at most one `engine.AcousticEnvironment`; `engine.AudioEmitter` selects exactly one nonempty `clip` (`audio` asset) or `graph` (`graph` asset of kind `audio`) at runtime. File clips use bounded resident decoding by default or incremental decoding with `streamed: true`; graphs use bounded procedural streaming with atomic initial `parameters`. Nonresident sources reject `looped: true`; empty default emitter references remain structurally valid for authoring. `engine.AcousticGeometry.mesh` and `engine.AcousticVolume.mesh` must reference `mesh` assets, and `engine.AcousticEnvironment.geometry.asset` an `acoustics` asset.",
    "A scene may contain at most one `engine.NetworkSession`; `engine.NetworkReplication` requires `engine.NetworkReplica` on the same entity, and `engine.NetworkHitboxes` and `engine.NetworkVoice` require a Transform.",
    "LightmapStatic requires a MeshRenderer or a light (DirectionalLight, PointLight, SpotLight or AreaLight) on the same entity; without a MeshRenderer its density, receive and side must keep their defaults.",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_camera_schema_accepts_the_scene_paths_example() {
        let scene: Value =
            serde_json::from_str(include_str!("../../../../examples/scene-paths/scene.json"))
                .unwrap();
        let camera = &scene["entities"][0]["components"]["Camera3D"];
        let doc = component_docs()
            .into_iter()
            .find(|d| d.name == "Camera3D")
            .unwrap();
        assert_eq!(doc.schema["additionalProperties"], false);
        for key in camera.as_object().unwrap().keys() {
            assert!(!doc.schema["properties"][key].is_null(), "{key}");
        }
        let path = &doc.schema["properties"]["path_tracing"]["oneOf"][0];
        let validate = |value: &Value| crate::catalog::validate_value(path, value, 0);
        validate(&camera["path_tracing"]).unwrap();
        for bad in [
            json!({"samples": 65}),
            json!({"max_bounces": 9}),
            json!({"quality": "ultra"}),
            json!({"denoise": true}),
        ] {
            assert!(validate(&bad).is_err(), "{bad}");
        }
        // The schema defaults are the component's own.
        let defaults: serde_json::Map<_, _> = path["properties"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(name, schema)| (name.clone(), schema["default"].clone()))
            .collect();
        assert_eq!(
            Value::from(defaults),
            serde_json::to_value(crate::rendering3d::PathTracing3D::default()).unwrap()
        );
    }
}
