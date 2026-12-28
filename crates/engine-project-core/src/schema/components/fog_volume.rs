//! The `FogVolume` component: its registration. The schema text is in `fog_volume_docs.rs`.
use crate::rendering3d::FogVolume;
use crate::schema::fog_volume_docs::fog_volume_doc;
use crate::{
    Result,
    schema::{Authored, ComponentDoc, Scene, SceneEntity},
};

impl Authored for FogVolume {
    const RANK: u16 = 210;
    const ORDER: u16 = 100;
    fn doc() -> ComponentDoc {
        fog_volume_doc()
    }
    fn check(&self, scene: &Scene, entity: &SceneEntity) -> Result<()> {
        self.validate()?;
        if entity.components.transform.is_none() {
            return Err(scene.component_error(entity, "FogVolume requires Transform"));
        }
        Ok(())
    }
}
