//! Crowd steering service: `engine.CrowdAgent`, `engine.NavigationObstacle`,
//! `engine.OffMeshLink` and `engine.Formation` over `engine_navigation::Crowd`.
//!
//! One crowd exists per navmesh asset id, so agents on the same mesh avoid each other; the mesh
//! and its overlay come from the shared navigation service. Everything is keyed by `BTreeMap`, so output order is deterministic.
use super::navigation::{NavigationMap, NavigationService, origin, reframe};
use super::*;
use engine_navigation::{
    AgentDesc, AgentId, Crowd, CrowdEvent, CrowdSettings, FormationAnchor, FormationDesc,
    FormationId, GoalOutcome, NavContext,
};

const MAX_AGENTS: usize = 1024;
const MAX_FORMATIONS: usize = 64;

struct Group {
    crowd: Crowd,
}
struct AgentState {
    id: AgentId,
    mesh: String,
    config: CrowdAgent,
}
struct FormationState {
    mesh: String,
    id: FormationId,
    applied: Option<(FormationDesc, Vec<AgentId>)>,
}
#[derive(Default)]
pub(super) struct Crowds {
    groups: BTreeMap<String, Group>,
    agents: BTreeMap<Entity, AgentState>,
    formations: BTreeMap<Entity, FormationState>,
    next_id: u32,
}

fn authored(world: &World, entity: Entity) -> Option<String> {
    world
        .get::<crate::runtime::AuthoredId>(entity)
        .map(|a| a.id.clone())
}
fn map_of<'a>(service: &'a NavigationService, mesh: &str) -> Result<&'a NavigationMap> {
    service
        .map(mesh)
        .ok_or_else(|| invalid("Unknown navigation mesh"))
}
fn finite_in(v: f32, lo: f32, hi: f32) -> bool {
    v.is_finite() && (lo..=hi).contains(&v)
}
fn check_agent(c: &CrowdAgent) -> Result<()> {
    if !finite_in(c.radius, 0.01, 100.)
        || !finite_in(c.max_speed, 0., 1000.)
        || !finite_in(c.arrival_radius, 0.001, 100.)
        || c.target.is_some_and(|t| t.iter().any(|v| !v.is_finite()))
    {
        return Err(invalid("Invalid crowd agent configuration"));
    }
    Ok(())
}

fn check_authored(
    agents: &BTreeMap<Entity, CrowdAgent>,
    formations: &BTreeMap<Entity, Formation>,
) -> Result<()> {
    if agents.len() > MAX_AGENTS || formations.len() > MAX_FORMATIONS {
        return Err(invalid("Crowd capacity exceeded"));
    }
    for c in agents.values() {
        check_agent(c)?;
    }
    for c in formations.values() {
        if c.slots.len() > 256
            || !c.yaw.is_finite()
            || c.slots.iter().flatten().any(|v| !v.is_finite())
        {
            return Err(invalid("Invalid formation configuration"));
        }
    }
    Ok(())
}

impl Crowds {
    #[allow(clippy::expect_used)] // Invariant: a missing group is inserted before the lookup.
    fn group(&mut self, id: &str) -> Result<&mut Group> {
        if !self.groups.contains_key(id) {
            let crowd = Crowd::new(CrowdSettings {
                max_agents: MAX_AGENTS,
                ..Default::default()
            })
            .map_err(mapped)?;
            self.groups.insert(id.to_string(), Group { crowd });
        }
        Ok(self.groups.get_mut(id).expect("group inserted"))
    }
    fn fresh_id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    pub fn sync(&mut self, world: &mut World, service: &NavigationService) -> Result<()> {
        // Gather authored state in entity order.
        let agents = crate::walk::cloned::<CrowdAgent>(world);
        let formations = crate::walk::cloned::<Formation>(world);
        check_authored(&agents, &formations)?;

        self.remove_gone(&agents, &formations);

        // Agents.
        for (e, c) in &agents {
            let Some(mesh) = &c.navmesh else { continue };
            let position = Vec3::from(reframe(
                world_pose(world, *e)?.2.to_array(),
                origin(world),
                [0.; 3],
            ));
            if !self.agents.contains_key(e) {
                self.add_agent(*e, c, mesh, position)?;
            }
            let map = map_of(service, mesh)?;
            self.update_agent(world, map, *e, c, mesh, position)?;
        }

        self.sync_formations(world, &agents, &formations)?;

        // Drop groups that nothing references any more.
        let used: BTreeSet<&str> = self
            .agents
            .values()
            .map(|s| s.mesh.as_str())
            .chain(self.formations.values().map(|s| s.mesh.as_str()))
            .collect();
        self.groups.retain(|id, _| used.contains(id.as_str()));
        Ok(())
    }

    /// Removals (component gone, disabled, or moved to another mesh).
    #[allow(clippy::expect_used)] // Invariant: each `gone` key was just read from its map.
    fn remove_gone(
        &mut self,
        agents: &BTreeMap<Entity, CrowdAgent>,
        formations: &BTreeMap<Entity, Formation>,
    ) {
        let gone: Vec<Entity> = self
            .agents
            .iter()
            .filter(|(e, s)| {
                agents
                    .get(e)
                    .is_none_or(|c| c.navmesh.as_deref() != Some(s.mesh.as_str()))
            })
            .map(|(e, _)| *e)
            .collect();
        for e in gone {
            let s = self.agents.remove(&e).expect("listed agent");
            if let Some(g) = self.groups.get_mut(&s.mesh) {
                g.crowd.remove_agent(s.id);
            }
        }
        let gone: Vec<Entity> = self
            .formations
            .iter()
            .filter(|(e, s)| {
                formations
                    .get(e)
                    .is_none_or(|c| c.navmesh.as_deref() != Some(s.mesh.as_str()))
            })
            .map(|(e, _)| *e)
            .collect();
        for e in gone {
            let s = self.formations.remove(&e).expect("listed formation");
            if let Some(g) = self.groups.get_mut(&s.mesh) {
                g.crowd.remove_formation(s.id);
            }
        }
    }

    fn add_agent(&mut self, e: Entity, c: &CrowdAgent, mesh: &str, position: Vec3) -> Result<()> {
        let group = self.group(mesh)?;
        let id = group
            .crowd
            .add_agent(AgentDesc {
                position,
                radius: c.radius,
                max_speed: c.max_speed,
                arrival_radius: c.arrival_radius,
            })
            .map_err(mapped)?;
        self.agents.insert(
            e,
            AgentState {
                id,
                mesh: mesh.to_string(),
                config: CrowdAgent {
                    target: None,
                    formation: None,
                    ..c.clone()
                },
            },
        );
        Ok(())
    }

    /// Applies the authored changes of one synced agent and reports the outcome of a new goal.
    #[allow(clippy::expect_used)] // Invariant: `sync` added the agent and its group on `mesh`.
    fn update_agent(
        &mut self,
        world: &mut World,
        map: &NavigationMap,
        e: Entity,
        c: &CrowdAgent,
        mesh: &str,
        position: Vec3,
    ) -> Result<()> {
        let state = self.agents.get_mut(&e).expect("agent exists");
        let id = state.id;
        let group = self.groups.get_mut(mesh).expect("group exists");
        // External pose writes (teleports) win.
        let current = group.crowd.agent(id).expect("crowd agent").position;
        if current.distance(position) > 1e-3 {
            group.crowd.teleport(id, position).map_err(mapped)?;
        }
        if state.config.radius != c.radius || state.config.max_speed != c.max_speed {
            group
                .crowd
                .set_agent_params(id, c.radius, c.max_speed)
                .map_err(mapped)?;
            state.config.radius = c.radius;
            state.config.max_speed = c.max_speed;
        }
        let goal_changed = state.config.target != c.target || state.config.repath != c.repath;
        let formation_changed = state.config.formation != c.formation;
        state.config.formation = c.formation.clone();
        state.config.arrival_radius = c.arrival_radius;
        if formation_changed && c.formation.is_none() {
            group.crowd.clear_goal(id).map_err(mapped)?;
        }
        if goal_changed && c.formation.is_none() {
            state.config.target = c.target;
            state.config.repath = c.repath;
            match c.target {
                Some(t) => {
                    let outcome = {
                        let ctx = NavContext {
                            mesh: &map.mesh,
                            overlay: Some(&map.overlay),
                            query: QuerySettings::default(),
                        };
                        group
                            .crowd
                            .set_goal(id, Vec3::from(t), &ctx)
                            .map_err(mapped)?
                    };
                    let (name, payload) = match outcome {
                        GoalOutcome::Reached => {
                            ("navigation.repathed", serde_json::json!({"target":t}))
                        }
                        GoalOutcome::Unreachable => (
                            "navigation.failed",
                            serde_json::json!({"target":t,"reason":"unreachable"}),
                        ),
                        GoalOutcome::BudgetExceeded => (
                            "navigation.failed",
                            serde_json::json!({"target":t,"reason":"budget_exceeded"}),
                        ),
                    };
                    emit(world, e, None, name, payload)?;
                }
                None => group.crowd.clear_goal(id).map_err(mapped)?,
            }
        } else if c.formation.is_some() {
            state.config.target = c.target;
            state.config.repath = c.repath;
        }
        Ok(())
    }

    /// Membership follows `CrowdAgent.formation` naming the formation entity.
    #[allow(clippy::expect_used)] // Invariant: the state was inserted above when it was missing.
    fn sync_formations(
        &mut self,
        world: &World,
        agents: &BTreeMap<Entity, CrowdAgent>,
        formations: &BTreeMap<Entity, Formation>,
    ) -> Result<()> {
        for (e, c) in formations {
            let Some(mesh) = &c.navmesh else { continue };
            let Some(own_id) = authored(world, *e) else {
                continue;
            };
            let position = Vec3::from(reframe(
                world_pose(world, *e)?.2.to_array(),
                origin(world),
                [0.; 3],
            ));
            let members: Vec<(Entity, AgentId)> = agents
                .iter()
                .filter(|(_, a)| {
                    a.formation.as_deref() == Some(own_id.as_str())
                        && a.navmesh.as_deref() == Some(mesh.as_str())
                })
                .filter_map(|(m, _)| Some((*m, self.agents.get(m)?.id)))
                .collect();
            let leader = c
                .leader
                .as_deref()
                .and_then(|l| crate::services::find_entity(world, l))
                .and_then(|l| self.agents.get(&l))
                .filter(|s| s.mesh == *mesh)
                .map(|s| s.id);
            let desc = FormationDesc {
                slots: c.slots.clone(),
                anchor: match leader {
                    Some(id) => FormationAnchor::Leader(id),
                    None => FormationAnchor::Fixed(position.to_array()),
                },
                yaw: c.yaw,
                follow_heading: c.follow_heading,
            };
            let ids: Vec<AgentId> = members.iter().map(|(_, id)| *id).collect();
            if !self.formations.contains_key(e) {
                let id = self.fresh_id();
                self.formations.insert(
                    *e,
                    FormationState {
                        mesh: mesh.clone(),
                        id,
                        applied: None,
                    },
                );
            }
            let fid = self.formations[e].id;
            let (anchor_changed, members_changed) = {
                let previous = self.formations[e].applied.as_ref();
                (
                    previous.map(|(d, _)| d) != Some(&desc),
                    previous.map(|(_, m)| m) != Some(&ids),
                )
            };
            let group = self.group(mesh)?;
            if anchor_changed {
                group
                    .crowd
                    .set_formation(fid, desc.clone())
                    .map_err(mapped)?;
            }
            if members_changed {
                group.crowd.assign_formation(fid, &ids).map_err(mapped)?;
            }
            if anchor_changed || members_changed {
                self.formations
                    .get_mut(e)
                    .expect("formation exists")
                    .applied = Some((desc, ids));
            }
        }
        Ok(())
    }

    #[allow(clippy::expect_used)] // Invariant: `mesh` is a key of `groups`, which the loop keeps.
    pub fn step(&mut self, world: &mut World, service: &NavigationService, dt: f32) -> Result<()> {
        let dt = dt.clamp(0., 1.);
        if dt == 0. {
            return Ok(());
        }
        let frame = origin(world);
        let ids: Vec<String> = self.groups.keys().cloned().collect();
        for mesh in ids {
            let reverse: BTreeMap<AgentId, Entity> = self
                .agents
                .iter()
                .filter(|(_, s)| s.mesh == mesh)
                .map(|(e, s)| (s.id, *e))
                .collect();
            let map = map_of(service, &mesh)?;
            let crowd = &mut self.groups.get_mut(&mesh).expect("group exists").crowd;
            let ctx = NavContext {
                mesh: &map.mesh,
                overlay: Some(&map.overlay),
                query: QuerySettings::default(),
            };
            let entity_of = |world: &World, link| {
                service
                    .link_entity(&mesh, link)
                    .and_then(|l| authored(world, l))
            };
            let events = crowd.step(dt, Some(&ctx)).map_err(mapped)?;
            for event in events {
                let (agent, name, payload) = match event {
                    CrowdEvent::Arrived { agent } => {
                        let p = crowd
                            .agent(agent)
                            .map(|a| reframe(a.position.to_array(), [0.; 3], frame));
                        (
                            agent,
                            "navigation.arrived",
                            serde_json::json!({"position":p}),
                        )
                    }
                    CrowdEvent::LinkEntered { agent, link } => (
                        agent,
                        "navigation.link_entered",
                        serde_json::json!({"link":entity_of(world, link)}),
                    ),
                    CrowdEvent::LinkExited { agent, link } => (
                        agent,
                        "navigation.link_exited",
                        serde_json::json!({"link":entity_of(world, link)}),
                    ),
                    CrowdEvent::Repathed { agent } => (
                        agent,
                        "navigation.repathed",
                        serde_json::json!({"reason":"invalidated"}),
                    ),
                    CrowdEvent::PathFailed { agent } => (
                        agent,
                        "navigation.failed",
                        serde_json::json!({"reason":"blocked"}),
                    ),
                    // `CrowdEvent` is `#[non_exhaustive]`; events added later are not
                    // forwarded until they get a script event name here.
                    _ => continue,
                };
                if let Some(entity) = reverse.get(&agent) {
                    emit(world, *entity, None, name, payload)?;
                }
            }
            for (agent, position) in crowd.positions() {
                if let Some(entity) = reverse.get(&agent) {
                    let local = reframe(position.to_array(), [0.; 3], frame);
                    crate::transforms::set_world_position(world, *entity, local)?;
                }
            }
        }
        Ok(())
    }
}
