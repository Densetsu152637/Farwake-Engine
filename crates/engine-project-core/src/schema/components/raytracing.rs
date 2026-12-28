//! The `RayTracing` component: its registration. The schema text is in `post_docs.rs`.
use crate::raytracing::RayTracing;
use crate::schema::post_docs::ray_tracing_doc;
use crate::{
    Result,
    schema::{Authored, ComponentDoc, Scene, SceneEntity},
};

impl Authored for RayTracing {
    const RANK: u16 = 190;
    const ORDER: u16 = 80;
    fn doc() -> ComponentDoc {
        ray_tracing_doc()
    }
    fn check(&self, _: &Scene, _: &SceneEntity) -> Result<()> {
        self.validate()
    }
}
