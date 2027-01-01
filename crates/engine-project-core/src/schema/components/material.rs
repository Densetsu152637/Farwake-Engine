//! The `MeshMaterial` component: its registration and schema.
use crate::rendering3d::MeshMaterial;
use crate::schema::docs::{closed, version};
use crate::{
    Result,
    schema::{Authored, ComponentDoc, Scene, SceneEntity},
};
use serde_json::{Value, json};

impl Authored for MeshMaterial {
    const RANK: u16 = 20;
    const ORDER: u16 = 20;
    fn doc() -> ComponentDoc {
        ComponentDoc {
            name: "MeshMaterial",
            description: "Material for MeshRenderer or SpriteRenderer: custom WGSL shader or material graph, texture, tint and 3D transparency/lighting controls.",
            requires: &[],
            schema: closed(
                json!({"version":version(),"shader":{"type":["string","null"],"description":"Catalog shader asset ID or graph asset ID whose document kind is material."},"texture":{"type":["string","null"],"description":"Catalog texture asset ID, or stream:<name> for a texture stream registered natively at runtime (video, camera feeds)."},"tint":{"type":"array","items":{"type":"number","minimum":0,"maximum":1},"minItems":4,"maxItems":4,"default":[1,1,1,1]},"unlit":{"type":"boolean","default":false},"transparent":{"type":"boolean","default":false},"metallic":{"type":"number","minimum":0,"maximum":1,"default":0},"roughness":{"type":"number","minimum":0,"maximum":1,"default":0.5},"cast_shadows":{"type":"boolean","default":true},"receive_shadows":{"type":"boolean","default":true},"normal_scale":{"type":"number","minimum":0,"maximum":10,"default":1},"normal_texture":{"type":["string","null"],"minLength":1},"emissive":{"type":"array","items":{"type":"number","minimum":0,"maximum":65504},"minItems":3,"maxItems":3,"default":[0,0,0]},"emissive_texture":{"type":["string","null"],"minLength":1},"occlusion_texture":{"type":["string","null"],"minLength":1},"occlusion_strength":{"type":"number","minimum":0,"maximum":1,"default":1},"alpha_cutoff":{"type":["number","null"],"minimum":0,"maximum":1,"description":"Built-in opaque mesh cutoff after texture, vertex and tint alpha."},"glass":glass_schema(),"layers":layers_schema(),"subsurface":subsurface_schema(),"metallic_roughness_texture":{"type":["string","null"],"minLength":1}}),
                &[],
            ),
            example: json!({"tint":[0.4,0.8,1.0,1.0],"unlit":true}),
        }
    }
    fn check(&self, _: &Scene, _: &SceneEntity) -> Result<()> {
        self.validate()
    }
}

fn glass_schema() -> Value {
    let distance = json!({"type":"number","minimum":0,"maximum":10000});
    let glass = closed(
        json!({
            "transmission":{"type":"number","minimum":0,"maximum":1,"default":0},
            "ior":{"type":"number","minimum":1,"maximum":3,"default":1.5},
            "thickness":distance, "absorption":{"type":"array","items":distance,"minItems":3,"maxItems":3},
            "quality":{"enum":["blend","refract"],"default":"refract"}
        }),
        &[],
    );
    json!({"anyOf":[glass,{"type":"null"}]})
}

fn layers_schema() -> Value {
    let factor = json!({"type":"number","minimum":0,"maximum":1});
    let layers = closed(
        json!({
            "clear_coat": factor, "coat_roughness": factor, "sheen": factor,
            "sheen_tint":{"type":"array","items":factor,"minItems":3,"maxItems":3}
        }),
        &[],
    );
    json!({"anyOf":[layers,{"type":"null"}]})
}

fn subsurface_schema() -> Value {
    let factor = json!({"type":"number","minimum":0,"maximum":1});
    let rgb = json!({"type":"array","items":factor,"minItems":3,"maxItems":3});
    let profile = closed(
        json!({
            "distance":rgb, "tint":rgb, "strength":factor,
            "thickness":{"anyOf":[factor,{"type":"null"}]},
            "thickness_from_red":{"type":"boolean"},
            "quality":{"enum":["low","high","geometry"]}
        }),
        &[],
    );
    json!({"anyOf":[profile,{"type":"null"}]})
}
