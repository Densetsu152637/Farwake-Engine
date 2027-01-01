//! Kernel: authored entities into the ECS world. Imports only core-layer modules
//! (`scripts/ci/check-project-layers.sh`).
use crate::{
    Result, gameplay2d,
    runtime::{AuthoredId, EntityLookup},
    schema::{Scene, SceneEntity},
};
use bevy_ecs::prelude::{Entity, World};

/// The collision set of a scene's colliders.
///
/// # Errors
/// The errors of resolving an entity's world transform.
#[doc(hidden)]
pub fn collision_from_scene(scene: &Scene) -> Result<gameplay2d::World> {
    let mut world = gameplay2d::World::default();
    for entity in &scene.entities {
        if let Some(collider) = &entity.components.collider_2d {
            world.upsert(
                entity.id.clone(),
                crate::transforms::collider_body(
                    crate::transforms::scene_world_transform(scene, &entity.id)?,
                    collider,
                ),
            )?;
        }
    }
    Ok(world)
}
/// Inserts the authored components of `components` on `entity`.
///
/// # Panics
/// When `entity` does not exist in `world`.
#[doc(hidden)]
pub fn apply_components(world: &mut World, entity: Entity, authored: &SceneEntity) {
    let mut e = world.entity_mut(entity);
    e.insert(AuthoredId {
        id: authored.id.clone(),
        name: authored.name.clone(),
    });
    if let Some(parent) = &authored.parent {
        e.insert(crate::Parent(parent.clone()));
    } else {
        e.remove::<crate::Parent>();
    }
    let c = &authored.components;
    e.insert(crate::catalog::DynamicComponents(c.custom.clone()));
    c.insert_into(&mut e);
}
/// Spawns one authored entity and indexes it by ID.
///
/// # Panics
/// When `world` has no [`EntityLookup`] resource.
#[doc(hidden)]
pub fn spawn(world: &mut World, authored: &SceneEntity) -> Entity {
    let entity = world.spawn_empty().id();
    apply_components(world, entity, authored);
    world
        .resource_mut::<EntityLookup>()
        .0
        .insert(authored.id.clone(), entity);
    entity
}
