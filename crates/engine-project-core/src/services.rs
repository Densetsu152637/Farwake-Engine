//! Native script service functions borrow the same authoritative ECS world.
use crate::{
    Collider2D, Components, Error, Project, Result, Scene, SceneEntity,
    gameplay2d::{self, MoveResult},
    runtime::{
        AuthoredId, EntityLookup, PendingScene, ProjectResource, SceneChangeGuard, SceneRequest,
        ScriptRegistry,
    },
    schema::load_scene,
};
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::World;
use std::{collections::BTreeSet, path::PathBuf};
/// Recompute capture/lock state for same-callback reads after UI or control mutations.
///
/// # Panics
///
/// When `world` has no `UiModel` or `ControlLocks` resource.
pub fn gameplay_input(world: &World) -> crate::InputSnapshot {
    let mut input = world.resource::<crate::ui::UiModel>().gameplay_frame();
    if !world
        .resource::<crate::runtime::ControlLocks>()
        .0
        .is_empty()
    {
        input = crate::InputSnapshot {
            focused: input.focused,
            ..Default::default()
        };
    }
    input
}
/// Native schedules chain UI/control writers -> this exclusive gate -> gameplay readers.
///
/// # Panics
///
/// The panics of [`gameplay_input`].
pub fn refresh_gameplay_input(world: &mut World) {
    let input = gameplay_input(world);
    world.insert_resource(input);
}
/// The live entity with authored ID `id`.
pub fn find_entity(world: &World, id: &str) -> Option<Entity> {
    world
        .get_resource::<EntityLookup>()?
        .get(id)
        .filter(|e| world.get_entity(*e).is_ok())
}
/// Resolves a project asset or a mounted `@mount/id` to a canonical file. It does not check
/// the asset's kind; use `Project::resolve_asset_kind` first when the id comes from data.
///
/// # Errors
///
/// `runtime.project.unavailable` without a project, and the errors of
/// [`Project::resolve_asset`](crate::Project::resolve_asset).
pub fn resolve_asset(world: &World, id: &str) -> Result<PathBuf> {
    world
        .get_resource::<ProjectResource>()
        .ok_or_else(|| Error::new("runtime.project.unavailable", "No project resource"))?
        .0
        .resolve_asset(id)
}
/// Rebuilds the 2D collision world from the current transforms and colliders.
///
/// # Errors
///
/// The errors of [`refresh_world_transforms`](crate::refresh_world_transforms) and of adding a
/// collision body.
///
/// # Panics
///
/// When `world` has no [`gameplay2d::World`] resource.
pub fn sync_collision(world: &mut World) -> Result<()> {
    crate::refresh_world_transforms(world)?;
    let bodies: Vec<_> = crate::walk::with::<Collider2D>(world)
        .filter_map(|e| {
            Some((
                e.get::<AuthoredId>()?.id.clone(),
                e.get::<crate::WorldTransform>()?.to_owned(),
                e.get::<Collider2D>()?.clone(),
            ))
        })
        .collect();
    let mut collision = world.resource_mut::<gameplay2d::World>();
    let ids: BTreeSet<_> = bodies.iter().map(|(id, _, _)| id.clone()).collect();
    let removed: Vec<_> = collision
        .ids()
        .filter(|id| !ids.contains(*id))
        .map(str::to_owned)
        .collect();
    for id in removed {
        collision.remove(&id);
    }
    for (id, t, b) in bodies {
        collision.upsert(id, crate::transforms::collider_body(t, &b))?;
    }
    Ok(())
}
/// Moves the collider of entity `id` by `delta`, stopping at solids.
///
/// # Errors
///
/// The errors of [`sync_collision`] and of the collision move, `runtime.entity.unknown`, or a
/// transform error.
///
/// # Panics
///
/// The panics of [`sync_collision`].
pub fn move_entity(world: &mut World, id: &str, delta: [f32; 2]) -> Result<MoveResult> {
    sync_collision(world)?;
    let result = world
        .resource_mut::<gameplay2d::World>()
        .move_body(id, delta)?;
    let entity = find_entity(world, id)
        .ok_or_else(|| Error::new("runtime.entity.unknown", "Unknown entity"))?;
    let mut position = crate::world_transform(world, entity)?.position();
    position[..2].copy_from_slice(&result.position);
    crate::transforms::set_world_position(world, entity, position)?;
    Ok(result)
}
/// A position near the body `id` that overlaps no solid, or `None`; see
/// [`gameplay2d::World::find_safe`].
///
/// # Errors
///
/// The errors of [`sync_collision`], `collision.body.unknown`, and those of the search.
///
/// # Panics
///
/// The panics of [`sync_collision`].
pub fn safe_position(
    world: &mut World,
    id: &str,
    radius: f32,
    step: f32,
) -> Result<Option<[f32; 2]>> {
    sync_collision(world)?;
    let collision = world.resource::<gameplay2d::World>();
    let body = collision
        .body(id)
        .ok_or_else(|| Error::new("collision.body.unknown", "Unknown body"))?;
    collision.find_safe(body, radius, step, id)
}
/// The authored form of a live entity's components.
///
/// # Errors
///
/// `runtime.entity.dead`, `runtime.entity.unauthored`, or an error from reading its custom
/// components.
pub fn snapshot_entity(world: &World, entity: Entity) -> Result<SceneEntity> {
    let e = world
        .get_entity(entity)
        .map_err(|_| Error::new("runtime.entity.dead", "Entity no longer exists"))?;
    let id = e
        .get::<AuthoredId>()
        .ok_or_else(|| Error::new("runtime.entity.unauthored", "Entity has no authored ID"))?;
    Ok(SceneEntity {
        id: id.id.clone(),
        name: id.name.clone(),
        parent: e.get::<crate::Parent>().map(|p| p.0.clone()),
        components: Components::from_entity(&e, crate::catalog::snapshot(world, entity)?),
    })
}
/// Prepares a scene for play.
///
/// # Errors
/// The errors of looking up, loading and preparing the requested scene.
///
/// # Panics
/// When `world` has no [`ScriptRegistry`] resource.
#[doc(hidden)]
pub fn prepare_scene(
    world: &World,
    project: &Project,
    request: &SceneRequest,
) -> Result<(Scene, gameplay2d::World)> {
    let asset = project.require_asset(&request.asset, "scene")?;
    let mut scene = load_scene(&project.root, &asset.path)?;
    project.validate_scene(&scene)?;
    if !request.traveller.is_empty() {
        let traveller = find_entity(world, &request.traveller)
            .ok_or_else(|| Error::new("runtime.scene.traveller", "Traveller does not exist"))?;
        let mut old = snapshot_entity(world, traveller)?;
        if let Some(t) = &mut old.components.transform {
            let matrix =
                glam::Mat4::from_cols_array_2d(&crate::world_transform(world, traveller)?.matrix);
            let (scale, rotation, position) = matrix.to_scale_rotation_translation();
            t.position = position.to_array();
            t.rotation = rotation.to_array();
            t.scale = scale.to_array();
        }
        old.parent = None;
        if let Some(target) = scene
            .entities
            .iter_mut()
            .find(|e| e.id == request.traveller)
        {
            *target = old;
        } else {
            scene.entities.push(old);
        }
    }
    if !request.spawn.is_empty() {
        let position = crate::transforms::scene_world_transform(&scene, &request.spawn)
            .map_err(|_| {
                Error::new(
                    "runtime.scene.spawn",
                    "Spawn must name a transformed destination entity",
                )
            })?
            .position();
        scene
            .entities
            .iter_mut()
            .find(|e| e.id == request.traveller)
            .and_then(|e| e.components.transform.as_mut())
            .ok_or_else(|| {
                Error::new(
                    "runtime.scene.traveller",
                    "Spawn requires a transformed traveller",
                )
            })?
            .position = position;
    }
    project.validate_scene(&scene)?;
    let registry = world.resource::<ScriptRegistry>();
    let collision = crate::runtime::collision_from_scene(&scene)?;
    for entity in &scene.entities {
        if let Some(script) = &entity.components.script
            && !registry.factories.contains_key(&script.asset)
        {
            return Err(Error::new(
                "script.asset.unregistered",
                format!("Unregistered native script {}", script.asset),
            ));
        }
    }
    if let Some(body) = collision.body(&request.traveller)
        && !collision.is_safe(body, &request.traveller)?
    {
        return Err(Error::new(
            "runtime.scene.spawn.blocked",
            "Traveller spawn overlaps solid body",
        ));
    }
    Ok((scene, collision))
}
/// Queue one validated transition. No authored scene mutation occurs until tick completion.
///
/// # Errors
///
/// The scene change guard's error, the errors of loading and validating the destination
/// (`runtime.scene.*`, `script.asset.unregistered` and others), or `runtime.scene.pending`.
///
/// # Panics
///
/// When `world` has no `ProjectResource`, `ScriptRegistry` or `PendingScene` resource.
pub fn request_scene(world: &mut World, request: SceneRequest) -> Result<()> {
    let project = world.resource::<ProjectResource>().0.clone();
    if let Some(guard) = world.get_resource::<SceneChangeGuard>() {
        guard.0(world)?;
    }
    prepare_scene(world, &project, &request)?;
    if world.resource::<PendingScene>().0.is_some() {
        return Err(Error::new(
            "runtime.scene.pending",
            "Scene transition is already pending",
        ));
    }
    world.resource_mut::<PendingScene>().0 = Some(request);
    Ok(())
}

/// A component registered from its own module with one line in `schema/components.rs`, and
/// what that line alone gives it. MCP and document edits address components by these JSON keys.
#[cfg(test)]
pub(crate) mod registration_probe {
    use super::snapshot_entity;
    use crate::{
        Result,
        runtime::{EntityLookup, spawn, spawn::apply_components},
        schema::{Authored, COMPONENT_NAMES, ComponentDoc, Scene, SceneEntity, component_docs},
    };
    use bevy_ecs::prelude::{Component, World};
    use serde::{Deserialize, Serialize};
    use serde_json::json;

    #[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct Probe {
        value: u32,
    }

    impl Authored for Probe {
        fn doc() -> ComponentDoc {
            ComponentDoc {
                name: "RegistrationProbe",
                description: "Test only.",
                requires: &[],
                schema: json!({"type": "object"}),
                example: json!({"value": 1}),
            }
        }

        fn check(&self, scene: &Scene, entity: &SceneEntity) -> Result<()> {
            if self.value > 9 {
                return Err(scene.component_error(entity, "Invalid RegistrationProbe"));
            }
            Ok(())
        }
    }

    fn scene(components: &serde_json::Value) -> Scene {
        serde_json::from_value(json!({"schema": 1, "scene_id": "s",
            "entities": [{"id": "e", "name": "E", "components": components}]}))
        .unwrap()
    }

    #[test]
    fn one_registration_line_supplies_spawn_snapshot_names_and_docs() {
        assert_eq!(COMPONENT_NAMES.last(), Some(&"RegistrationProbe"));
        let docs = component_docs();
        assert!(docs.iter().map(|d| d.name).eq(COMPONENT_NAMES));

        let authored = scene(&json!({"RegistrationProbe": {"value": 3}}));
        let mut world = World::new();
        world.init_resource::<EntityLookup>();
        let entity = spawn(&mut world, &authored.entities[0]);
        assert_eq!(world.get::<Probe>(entity), Some(&Probe { value: 3 }));
        let snapshot = snapshot_entity(&world, entity).unwrap();
        assert_eq!(snapshot, authored.entities[0]);

        let removed = scene(&json!({}));
        apply_components(&mut world, entity, &removed.entities[0]);
        assert_eq!(world.get::<Probe>(entity), None);
    }

    #[test]
    fn one_registration_line_supplies_validation_and_the_document_key() {
        scene(&json!({"RegistrationProbe": {"value": 9}}))
            .validate()
            .unwrap();
        let invalid = scene(&json!({"RegistrationProbe": {"value": 10}}));
        let error = invalid.validate().unwrap_err();
        assert!(error.to_string().contains("Invalid RegistrationProbe"));

        let components = &invalid.entities[0].components;
        let mut value = serde_json::to_value(components).unwrap();
        assert_eq!(value, json!({"RegistrationProbe": {"value": 10}}));
        value.as_object_mut().unwrap().remove("RegistrationProbe");
        let removed = scene(&value);
        assert_eq!(removed.entities[0].components.registration_probe, None);
    }
}
