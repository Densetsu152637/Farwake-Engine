//! Authored pose graphs evaluated in the animation stage before physics and skinning.
use super::physics::Physics;
use super::*;
use engine_animation::{
    LocalPose, Skeleton,
    graph::{Graph, GraphPlayer, GraphRigs, GroundHit, StateEvent, StatePhase},
};
use std::{cell::RefCell, sync::Arc};

pub(super) fn bindings(
    world: &World,
    owner: Entity,
    config: &AnimationGraphPlayer,
) -> Result<Vec<Entity>> {
    if config.parameters.len() > 64 {
        return Err(invalid("Animation graph parameter override limit exceeded"));
    }
    if config.clips.len() > 256 {
        return Err(invalid("Animation graph clip override limit exceeded"));
    }
    let is_remote = |entity| {
        world
            .get::<crate::networking::NetworkReplica>(entity)
            .is_some_and(|replica| replica.authority == crate::networking::ReplicaAuthority::Remote)
    };
    if is_remote(owner) {
        return Err(invalid("Remote replica cannot own an animation graph"));
    }
    let targets = animation::bindings(
        world,
        owner,
        &AnimationPlayer {
            bindings: config.bindings.clone(),
            ..Default::default()
        },
    )?;
    if targets.iter().any(|entity| is_remote(*entity)) {
        return Err(invalid(
            "Animation graph target already has remote network pose authority",
        ));
    }
    Ok(targets)
}
struct Player {
    config: AnimationGraphPlayer,
    targets: Vec<Entity>,
    player: GraphPlayer,
    rig: Option<RigBinding>,
    uses_world_space: bool,
    /// Frame of the original local pose, retained across clip overrides.
    rest_origin: [f64; 3],
    /// Frame of the most recent world-space filter evaluation.
    origin: [f64; 3],
    /// State events of the binding evaluation, delivered with the next step.
    pending: Vec<StateEvent>,
}
/// Compiles the graph, loads its clips and rig and starts a player over the bound `targets`.
#[allow(clippy::expect_used)] // Invariant: `bindings` checked each `Transform`; rig is `Some`.
fn load_player(
    world: &World,
    config: &AnimationGraphPlayer,
    targets: Vec<Entity>,
    previous: Option<&Player>,
) -> Result<Player> {
    let project = &world.resource::<crate::runtime::ProjectResource>().0;
    let document = crate::graphs::load_graph(project, &config.graph)?;
    let graph = Arc::new(
        Graph::compile(&document)
            .map_err(|d| crate::graphs::into_error(d, std::path::Path::new(&config.graph)))?,
    );
    if let Some(id) = config
        .clips
        .keys()
        .find(|key| !graph.clip_ids().any(|id| id == key.as_str()))
    {
        return Err(invalid(format!(
            "Animation graph has no clip {id} to override"
        )));
    }
    let clips = graph
        .clip_ids()
        .map(|id| {
            let asset = config.clips.get(id).map_or(id, String::as_str);
            Ok((id.to_owned(), load_clip(project, asset)?))
        })
        .collect::<Result<_>>()?;
    let previous = previous.filter(|p| p.config.rig == config.rig && p.targets == targets);
    let origin = super::navigation::origin(world);
    let rest_origin = previous.map_or(origin, |p| p.rest_origin);
    let rest = if let Some(previous) = previous {
        // A clip override may leave a joint unkeyed. Its current transform is the
        // previous clip's output, not the pose originally bound to this skeleton.
        previous.player.rest_pose().to_vec()
    } else {
        targets
            .iter()
            .map(|target| {
                let transform = world
                    .get::<Transform>(*target)
                    .expect("validated graph binding");
                LocalPose {
                    translation: Vec3::from(transform.position),
                    rotation: Quat::from_array(transform.rotation).normalize(),
                    scale: Vec3::from(transform.scale),
                }
            })
            .collect()
    };
    let rig = config
        .rig
        .as_deref()
        .map(|id| RigBinding::load(project, id, world, &targets))
        .transpose()?;
    let uses_world_space = graph.uses_world_space();
    let mut player = if let Some(rig) = &rig {
        let skeleton = Skeleton::new(
            rig.parents.clone(),
            vec![Mat4::IDENTITY; targets.len()],
            rest,
        )
        .map_err(mapped)?;
        let skeleton = Arc::new(skeleton);
        if graph.retargets().next().is_some() {
            let sources = graph
                .source_rig_ids()
                .map(|id| {
                    Ok((
                        id.to_owned(),
                        crate::graphs::load_animation_rig(project, id)?,
                    ))
                })
                .collect::<Result<BTreeMap<_, _>>>()?;
            let bindings = GraphRigs::new(
                config.rig.clone().expect("present rig binding"),
                skeleton,
                sources,
            )
            .map_err(mapped)?;
            GraphPlayer::with_rigs(graph, bindings, clips, &config.parameters).map_err(mapped)?
        } else {
            GraphPlayer::with_skeleton(graph, skeleton, clips, &config.parameters)
                .map_err(mapped)?
        }
    } else {
        GraphPlayer::with_parameters(graph, rest, clips, &config.parameters).map_err(mapped)?
    };
    // Apply startup transitions at time zero without advancing any clip clock.
    player.update(0.).map_err(mapped)?;
    let pending = player
        .state_events()
        .iter()
        .filter(|event| event.phase != StatePhase::Update)
        .cloned()
        .collect();
    Ok(Player {
        config: config.clone(),
        targets,
        player,
        rig,
        uses_world_space,
        rest_origin,
        origin,
        pending,
    })
}
/// Drops consumed triggers from the authored overrides, so the next synchronization does
/// not set them again.
fn consume_triggers(world: &mut World, owner: Entity, player: &mut Player) {
    if player.player.consumed_triggers().is_empty() {
        return;
    }
    let Some(mut config) = world.get_mut::<AnimationGraphPlayer>(owner) else {
        return;
    };
    for name in player.player.consumed_triggers() {
        if let Some(value) = config.parameters.get_mut(name) {
            *value = serde_json::Value::Bool(false);
        }
    }
    player.config = config.clone();
}
/// Skeleton space to world space: the transform of the bound joints' common parent.
fn skeleton_space(world: &World, targets: &[Entity]) -> Result<(Mat4, Option<Entity>)> {
    let bound: BTreeSet<_> = targets.iter().copied().collect();
    let mut current = targets.first().copied();
    // Bound hierarchies are acyclic; the bound stops a broken one.
    for _ in 0..=targets.len() {
        let Some(parent) = current
            .and_then(|entity| world.get::<crate::Parent>(entity))
            .and_then(|parent| crate::services::find_entity(world, &parent.0))
        else {
            break;
        };
        if !bound.contains(&parent) {
            let matrix = crate::world_transform(world, parent)?.matrix;
            return Ok((Mat4::from_cols_array_2d(&matrix), Some(parent)));
        }
        current = Some(parent);
    }
    Ok((Mat4::IDENTITY, None))
}
/// Advances one player in its world, casting its foot traces against the physics colliders.
fn update_grounded(
    world: &World,
    owner: Entity,
    player: &mut Player,
    physics: &Physics,
    dt: f32,
) -> Result<Vec<engine_animation::graph::GraphEvent>> {
    if !player.uses_world_space {
        return player.player.update(dt).map_err(mapped);
    }
    let (mut space, anchor) = skeleton_space(world, &player.targets)?;
    let current = super::navigation::origin(world);
    if anchor.is_none() && player.rig.is_some() {
        // Without an external parent the binding frame is the skeleton's anchor.
        let offset = super::navigation::reframe([0.; 3], player.rest_origin, current);
        space = Mat4::from_translation(Vec3::from(offset));
    }
    if current != player.origin {
        let delta = std::array::from_fn(|i| current[i] - player.origin[i]);
        player.player.shift_world_origin(delta).map_err(mapped)?;
        player.origin = current;
    }
    let inverse = space.inverse();
    // The traces pass through the player's own entities.
    let mut exclude = player.targets.clone();
    exclude.push(owner);
    exclude.extend(anchor);
    let failed = RefCell::new(None);
    let probe = |origin: Vec3, direction: Vec3, length: f32| {
        let ray = space.transform_vector3(direction);
        // Uniform scale carries lengths from skeleton space to world space.
        let hit = physics
            .ground_ray(
                space.transform_point3(origin),
                ray.normalize_or_zero(),
                length * ray.length(),
                &exclude,
            )
            .unwrap_or_else(|error| {
                failed.borrow_mut().get_or_insert(error);
                None
            });
        let (position, normal) = hit?;
        Some(GroundHit {
            position: inverse.transform_point3(position),
            normal: space
                .transpose()
                .transform_vector3(normal)
                .normalize_or_zero(),
        })
    };
    let events = player
        .player
        .update_in_world(dt, space, Some(&probe))
        .map_err(mapped)?;
    match failed.into_inner() {
        Some(error) => Err(error),
        None => Ok(events),
    }
}
fn emit_state(world: &mut World, owner: Entity, graph: &str, event: &StateEvent) -> Result<()> {
    let name = match event.phase {
        StatePhase::Enter => "animation.state.enter",
        StatePhase::Update => "animation.state.update",
        StatePhase::Exit => "animation.state.exit",
    };
    emit(
        world,
        owner,
        None,
        name,
        serde_json::json!({"graph":graph,"machine":event.machine,"state":event.state}),
    )
}
#[derive(Default)]
pub(super) struct GraphAnimations {
    players: BTreeMap<Entity, Player>,
    dropped_updates: u64,
}

/// Number of `animation.state.update` events skipped for lack of queue space since the
/// simulation was installed or reset. Returns zero when simulation is disabled.
pub fn dropped_animation_state_updates(world: &World) -> u64 {
    world
        .get_resource::<Services>()
        .map_or(0, |services| services.graph_animations.dropped_updates)
}

impl GraphAnimations {
    pub fn sync(&mut self, world: &mut World) -> Result<()> {
        self.players
            .retain(|entity, _| world.get::<AnimationGraphPlayer>(*entity).is_some());
        let mut bound = Vec::new();
        for entity in crate::walk::with::<AnimationGraphPlayer>(world) {
            let Some(config) = entity.get::<AnimationGraphPlayer>() else {
                continue;
            };
            let targets = bindings(world, entity.id(), config)?;
            let previous = self.players.get(&entity.id());
            let rebuild = previous.is_none_or(|p| {
                p.config.graph != config.graph
                    || p.config.rig != config.rig
                    || p.config.bindings != config.bindings
                    || p.config.clips != config.clips
                    || p.targets != targets
            });
            if rebuild {
                let player = load_player(world, config, targets, previous)?;
                self.players.insert(entity.id(), player);
                bound.push(entity.id());
            } else if let Some(player) = self.players.get_mut(&entity.id()) {
                if let Some(rig) = &player.rig {
                    rig.validate(world, &targets)?;
                }
                player
                    .player
                    .set_parameters(&config.parameters)
                    .map_err(mapped)?;
                player.config = config.clone();
            }
        }
        for owner in bound {
            if let Some(player) = self.players.get_mut(&owner) {
                consume_triggers(world, owner, player);
            }
        }
        // A graph's initial pose is authoritative on startup, including before first extraction.
        for player in self.players.values() {
            write_pose(world, player)?;
        }
        Ok(())
    }
    /// Advance every graph and return the number of state updates waiting for queue space.
    pub fn step(&mut self, world: &mut World, physics: &Physics, dt: f32) -> Result<u64> {
        let mut updates = 0;
        for (owner, player) in &mut self.players {
            let events = update_grounded(world, *owner, player, physics, dt)?;
            write_pose(world, player)?;
            consume_triggers(world, *owner, player);
            for event in events {
                let clip = player.config.clips.get(&event.clip).unwrap_or(&event.clip);
                emit(
                    world,
                    *owner,
                    None,
                    "animation.event",
                    serde_json::json!({"name":event.event.name,"time":event.event.time,"clip":clip,"graph":player.config.graph}),
                )?;
            }
            let pending = std::mem::take(&mut player.pending);
            for event in pending.iter().chain(player.player.state_events()) {
                if event.phase == StatePhase::Update {
                    updates += 1;
                } else {
                    emit_state(world, *owner, &player.config.graph, event)?;
                }
            }
        }
        Ok(updates)
    }

    /// Graph players retain the current tick's events. Revisit them in the same order
    /// after other simulation events so updates need no second queue.
    pub(super) fn emit_updates(&mut self, world: &mut World, mut remaining: u64) -> Result<()> {
        if remaining == 0 {
            return Ok(());
        }
        for (owner, player) in &self.players {
            for event in player.player.state_events() {
                if event.phase != StatePhase::Update {
                    continue;
                }
                match emit_state(world, *owner, &player.config.graph, event) {
                    Ok(()) => remaining -= 1,
                    Err(error)
                        if error
                            .diagnostics
                            .first()
                            .is_some_and(|d| d.code == "event.capacity") =>
                    {
                        self.dropped_updates = self.dropped_updates.saturating_add(remaining);
                        return Ok(());
                    }
                    Err(error) => return Err(error),
                }
            }
        }
        Ok(())
    }
}
fn write_pose(world: &mut World, player: &Player) -> Result<()> {
    let current = super::navigation::origin(world);
    let shifted_rig = player.rig.is_some() && current != player.rest_origin;
    for (target, pose) in player.targets.iter().zip(player.player.pose()) {
        let mut position = pose.translation.to_array();
        // Children already inherit the shift from their scene parent.
        if shifted_rig && world.get::<crate::Parent>(*target).is_none() {
            position = super::navigation::reframe(position, player.rest_origin, current);
        }
        let mut transform = world
            .get_mut::<Transform>(*target)
            .ok_or_else(|| invalid("Animation graph target removed"))?;
        transform.position = position;
        transform.rotation = pose.rotation.to_array();
        transform.scale = pose.scale.to_array();
    }
    Ok(())
}

/// Indexed topology comes from the validated imported model, never guessed from bindings.
struct RigBinding {
    parents: Vec<Option<usize>>,
}
impl RigBinding {
    fn load(project: &crate::Project, id: &str, world: &World, targets: &[Entity]) -> Result<Self> {
        let skeleton = crate::graphs::load_animation_rig(project, id)?;
        let rig = Self {
            parents: skeleton.parents().to_vec(),
        };
        rig.validate(world, targets)?;
        Ok(rig)
    }
    fn validate(&self, world: &World, targets: &[Entity]) -> Result<()> {
        if self.parents.len() != targets.len() {
            return Err(invalid(
                "IK rig requires bindings for every model node, including ancestors",
            ));
        }
        let ids = targets
            .iter()
            .map(|entity| {
                world
                    .get::<crate::AuthoredId>(*entity)
                    .map(|id| id.id.clone())
                    .ok_or_else(|| invalid("IK rig bindings require stable authored IDs"))
            })
            .collect::<Result<Vec<_>>>()?;
        let mut anchor: Option<Option<String>> = None;
        for (i, entity) in targets.iter().enumerate() {
            let actual = world
                .get::<crate::Parent>(*entity)
                .map(|parent| parent.0.clone());
            if let Some(parent) = self.parents[i] {
                if actual.as_deref() != Some(ids[parent].as_str()) {
                    return Err(invalid(
                        "IK rig binding hierarchy differs from model; include every ancestor",
                    ));
                }
            } else {
                if actual.as_ref().is_some_and(|id| ids.contains(id)) {
                    return Err(invalid("IK rig root has an unexpected bound parent"));
                }
                if let Some(expected) = &anchor {
                    if *expected != actual {
                        return Err(invalid("IK rig roots must share one external anchor"));
                    }
                } else {
                    anchor = Some(actual);
                }
            }
        }
        let mut current = anchor.flatten();
        let mut seen = BTreeSet::new();
        while let Some(id) = current {
            if !seen.insert(id.clone()) || seen.len() > 256 {
                return Err(invalid("Invalid IK external anchor hierarchy"));
            }
            let entity = crate::services::find_entity(world, &id)
                .ok_or_else(|| invalid("Missing IK external anchor"))?;
            let transform = world
                .get::<Transform>(entity)
                .ok_or_else(|| invalid("IK external anchor requires Transform"))?;
            let scale = Vec3::from(transform.scale);
            if !scale.is_finite()
                || scale.min_element() <= 0.
                || scale.max_element() - scale.min_element() > scale.max_element() * 1e-5
            {
                return Err(invalid(
                    "IK external anchor requires positive uniform scale",
                ));
            }
            // Also validates quaternion, singularity and finite composition for excluded ancestors.
            crate::world_transform(world, entity)?;
            current = world
                .get::<crate::Parent>(entity)
                .map(|parent| parent.0.clone());
        }
        Ok(())
    }
}
