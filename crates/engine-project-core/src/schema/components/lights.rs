//! The light components: their registrations. The schema text is in `light_docs.rs`.
use crate::lights::{AreaLight, DirectionalLight, PointLight, SpotLight};
use crate::schema::light_docs::{
    area_light_doc, directional_light_doc, point_light_doc, spot_light_doc,
};
use crate::{
    Result,
    schema::{Authored, ComponentDoc, Scene, SceneEntity},
};

impl Authored for DirectionalLight {
    const RANK: u16 = 130;
    const ORDER: u16 = 30;
    fn doc() -> ComponentDoc {
        directional_light_doc()
    }
    fn check(&self, _: &Scene, _: &SceneEntity) -> Result<()> {
        self.validate()
    }
}

impl Authored for PointLight {
    const RANK: u16 = 140;
    const ORDER: u16 = 40;
    fn doc() -> ComponentDoc {
        point_light_doc()
    }
    fn check(&self, scene: &Scene, entity: &SceneEntity) -> Result<()> {
        self.validate()?;
        if entity.components.transform.is_none() {
            return Err(scene.component_error(
                entity,
                "PointLight, SpotLight and AreaLight require Transform",
            ));
        }
        Ok(())
    }
}

impl Authored for SpotLight {
    const RANK: u16 = 150;
    const ORDER: u16 = 50;
    fn doc() -> ComponentDoc {
        spot_light_doc()
    }
    fn check(&self, scene: &Scene, entity: &SceneEntity) -> Result<()> {
        self.validate()?;
        if entity.components.transform.is_none() {
            return Err(scene.component_error(
                entity,
                "PointLight, SpotLight and AreaLight require Transform",
            ));
        }
        Ok(())
    }
}

impl Authored for AreaLight {
    const RANK: u16 = 160;
    const ORDER: u16 = 60;
    fn doc() -> ComponentDoc {
        area_light_doc()
    }
    fn check(&self, scene: &Scene, entity: &SceneEntity) -> Result<()> {
        self.validate()?;
        if entity.components.transform.is_none() {
            return Err(scene.component_error(
                entity,
                "PointLight, SpotLight and AreaLight require Transform",
            ));
        }
        Ok(())
    }
}
