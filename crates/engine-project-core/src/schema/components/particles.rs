//! The `ParticleEmitter` component: its registration. The schema text is in `particle_docs.rs`.
use crate::particles::ParticleEmitter;
use crate::schema::particle_docs::particle_emitter_doc;
use crate::{
    Result,
    schema::{Authored, ComponentDoc, Scene, SceneEntity},
};

impl Authored for ParticleEmitter {
    const RANK: u16 = 200;
    const ORDER: u16 = 90;
    fn doc() -> ComponentDoc {
        particle_emitter_doc()
    }
    fn check(&self, scene: &Scene, entity: &SceneEntity) -> Result<()> {
        self.validate()?;
        if entity.components.transform.is_none() {
            return Err(scene.component_error(entity, "ParticleEmitter requires Transform"));
        }
        Ok(())
    }
}
