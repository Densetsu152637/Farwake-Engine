//! Particle extraction.
use super::*;

impl Runtime {
    /// The particle input of the last completed scene tick: enabled
    /// `ParticleEmitter` components in stable ID order with their world
    /// transforms, the origin those are relative to and their textures. Cheap and independent of [`Self::extract_scene_frame`] so a
    /// host can feed the renderer once per tick (docs/rendering-particles.md).
    /// `tick` is zero and `dt` zero before the first tick.
    ///
    /// # Errors
    ///
    /// An emitter that fails validation, `render.particles.transform` for one without a
    /// `Transform`, `render.texture.unknown` for a texture that is not in the catalog, an unresolvable transform, or `render.particles.limit`.
    pub fn extract_particles(&self) -> Result<crate::particles::ParticleFrame> {
        use crate::particles::{
            MAX_PARTICLE_EMITTERS, MAX_TOTAL_EMITTER_CAPACITY, ParticleEmitter,
            ParticleEmitterInstance, ParticleFrame,
        };
        let world = self.app.world();
        let mut emitters = Vec::new();
        for entity in crate::walk::with::<ParticleEmitter>(world) {
            let Some(emitter) = entity.get::<ParticleEmitter>().filter(|e| e.enabled) else {
                continue;
            };
            emitter.validate()?;
            let id = entity
                .get::<AuthoredId>()
                .map(|id| id.id.clone())
                .unwrap_or_else(|| format!("entity:{}", entity.id().to_bits()));
            if entity.get::<Transform>().is_none() {
                return Err(Error::new(
                    "render.particles.transform",
                    format!("{id}: ParticleEmitter requires Transform"),
                ));
            }
            let texture = emitter
                .texture
                .as_ref()
                .map(|texture| {
                    self.content.textures.get(texture).cloned().ok_or_else(|| {
                        Error::new("render.texture.unknown", format!("{id}: {texture}"))
                    })
                })
                .transpose()?;
            emitters.push(ParticleEmitterInstance {
                texture,
                world: crate::world_transform(world, entity.id())?.matrix,
                emitter: emitter.clone(),
                id,
            });
        }
        emitters.sort_by(|a, b| a.id.cmp(&b.id));
        let total: u64 = emitters.iter().map(|e| u64::from(e.emitter.capacity)).sum();
        if emitters.len() > MAX_PARTICLE_EMITTERS || total > u64::from(MAX_TOTAL_EMITTER_CAPACITY) {
            return Err(Error::new(
                "render.particles.limit",
                format!(
                    "at most {MAX_PARTICLE_EMITTERS} enabled ParticleEmitters totalling \
                     {MAX_TOTAL_EMITTER_CAPACITY} particles; found {} totalling {total}",
                    emitters.len()
                ),
            ));
        }
        Ok(ParticleFrame {
            tick: self.ticks,
            dt: self.last_dt,
            origin: crate::world::coordinates::render_origin(world),
            emitters,
        })
    }
}
