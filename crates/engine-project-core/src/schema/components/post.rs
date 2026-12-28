//! The post-processing components: their registrations. The schema text is in `post_docs.rs`.
use crate::post::{PostProcess, PostProcessVolume};
use crate::schema::post_docs::{post_process_doc, post_process_volume_doc};
use crate::{
    Result,
    schema::{Authored, ComponentDoc, Scene, SceneEntity},
};

impl Authored for PostProcess {
    const RANK: u16 = 170;
    const ORDER: u16 = 70;
    fn doc() -> ComponentDoc {
        post_process_doc()
    }
    fn check(&self, _: &Scene, _: &SceneEntity) -> Result<()> {
        self.validate()
    }
}

impl Authored for PostProcessVolume {
    const RANK: u16 = 180;
    const ORDER: u16 = 110;
    fn doc() -> ComponentDoc {
        post_process_volume_doc()
    }
    fn check(&self, scene: &Scene, entity: &SceneEntity) -> Result<()> {
        self.validate()?;
        if self.is_local() && entity.components.transform.is_none() {
            return Err(
                scene.component_error(entity, "A non-global PostProcessVolume requires Transform")
            );
        }
        Ok(())
    }
}
