//! The one navigation service: per navmesh the baked mesh and the overlay of carved and
//! cost-raising obstacles and off-mesh links, shared by `engine.NavigationAgent` followers
//! (move_to, smart objects), crowd agents and environment queries.
use super::physics::CharacterController3D;
use super::*;
use crate::runtime::WorldOrigin;
use engine_navigation::{AgentDesc, AgentId, Crowd, CrowdSettings, RouteLink};

mod motion;
mod service;
pub use service::{NavigationMap, NavigationService, navigation_map};

const DEFAULT_AVOIDANCE_RADIUS: f32 = 0.4;
/// How close (XZ) a character controller must get to a waypoint.
const CONTROLLER_TOLERANCE: f32 = 0.05;

fn finite_in(v: f32, lo: f32, hi: f32) -> bool {
    v.is_finite() && (lo..=hi).contains(&v)
}

/// Navigation meshes, `target` and `waypoints` are absolute world coordinates (equal to local
/// ones while `WorldOrigin.offset` is zero). A follower walks its path in the local frame of
/// the origin that was current when the path was planned (`frame`) and converts to the
/// current local frame when it writes the `Transform`, so origin rebasing never moves it.
struct Follower {
    config: NavigationAgent,
    agent: engine_navigation::Agent,
    notified: bool,
    frame: [f64; 3],
    motion: Motive,
    /// Overlay revision the path was planned against.
    revision: u64,
    /// The previous route was invalidated before this sync had time to replace it.
    waiting: bool,
    /// First sync on which this route could not reserve planning work.
    deferred_since: Option<u64>,
    /// Original waypoints kept before a possible interpolated stopping point.
    route_points: usize,
    /// Off-mesh links of the path, and how many enter/exit events were reported.
    links: Vec<RouteLink>,
    reported: usize,
    /// Crowd agent of an avoiding follower and the path index its crowd path starts at.
    crowd: Option<(String, AgentId, usize)>,
}
/// Kinematic state carried across repaths.
#[derive(Clone, Copy, Default)]
struct Motive {
    speed: f32,
    heading: Option<Vec3>,
    /// Whether `desired_velocity` of a character controller was last written non-zero.
    driving: bool,
}
pub(super) fn origin(world: &World) -> [f64; 3] {
    world
        .get_resource::<WorldOrigin>()
        .map_or([0.0; 3], |o| o.offset)
}
/// `point` (in the frame `from`) expressed in the frame `to`, rounded once.
pub(super) fn reframe(point: [f32; 3], from: [f64; 3], to: [f64; 3]) -> [f32; 3] {
    std::array::from_fn(|i| (f64::from(point[i]) + from[i] - to[i]) as f32)
}
fn check_agent(c: &NavigationAgent) -> Result<()> {
    let positive = |v: Option<f32>| v.is_none_or(|v| v > 0. && v <= 1e6);
    if c.waypoints.len() > 65536
        || !c.speed.is_finite()
        || !(0.0..=1e6).contains(&c.speed)
        || c.navmesh.is_some() != c.target.is_some()
        || (c.navmesh.is_some() && !c.waypoints.is_empty())
        || !positive(c.acceleration)
        || !positive(c.deceleration)
        || !positive(c.turn_rate)
        || !c.stopping_distance.is_none_or(|v| finite_in(v, 0., 1e6))
        || !c.radius.is_none_or(|v| finite_in(v, 0.01, 100.))
        || c.filter.validate().is_err()
    {
        return Err(invalid("Invalid navigation agent configuration"));
    }
    Ok(())
}
fn set_velocity(world: &mut World, entity: Entity, velocity: Vec3) {
    if let Some(mut c) = world.get_mut::<CharacterController3D>(entity) {
        c.desired_velocity = velocity.to_array();
    }
}
/// A planned route in the frame of the current origin.
enum Plan {
    Path {
        points: Vec<Vec3>,
        polygons: usize,
        links: Vec<RouteLink>,
    },
    Failed(&'static str),
}
#[derive(Default)]
pub(super) struct Navigation {
    sync_index: u64,
    followers: BTreeMap<Entity, Follower>,
    crowds: BTreeMap<String, Crowd>,
}
impl Navigation {
    pub fn sync(&mut self, world: &mut World, service: &mut NavigationService) -> Result<()> {
        self.remove_followers(world);
        let configs: Vec<_> = crate::walk::with::<NavigationAgent>(world)
            .filter_map(|e| e.get::<NavigationAgent>().cloned().map(|c| (e.id(), c)))
            .collect();
        if configs.len() > 1024 {
            return Err(invalid("Navigation agent capacity exceeded"));
        }
        for (_, config) in &configs {
            check_agent(config)?;
        }
        service.sync(world)?;
        self.sync_index = self.sync_index.saturating_add(1);
        let mut query_work = 0usize;
        // New and edited agents plan first; replans then take what is left of the query
        // budget, the longest waiting first, so none is starved by entity order.
        let mut stale = Vec::new();
        for (entity, config) in configs {
            match self.followers.get(&entity) {
                Some(f) if f.config == config => {
                    // Revision counters are local to each mesh, never a global clock.
                    stale.push((f.deferred_since.unwrap_or(self.sync_index), entity));
                }
                _ => self.follow(world, service, entity, config, &mut query_work)?,
            }
        }
        stale.sort_unstable();
        for (_, entity) in stale {
            self.replan(world, service, entity, &mut query_work)?;
        }
        Ok(())
    }
    fn remove_followers(&mut self, world: &mut World) {
        let gone: Vec<Entity> = self
            .followers
            .keys()
            .copied()
            .filter(|e| world.get::<NavigationAgent>(*e).is_none())
            .collect();
        for e in gone {
            if let Some(f) = self.followers.remove(&e) {
                self.leave_crowd(f.crowd.as_ref());
                if f.motion.driving {
                    set_velocity(world, e, Vec3::ZERO);
                }
            }
        }
    }
    fn leave_crowd(&mut self, crowd: Option<&(String, AgentId, usize)>) {
        if let Some((mesh, id, _)) = crowd
            && let Some(c) = self.crowds.get_mut(mesh)
        {
            c.remove_agent(*id);
            if c.is_empty() {
                self.crowds.remove(mesh);
            }
        }
    }
    /// Builds the follower of a new or edited agent: plans its path and reports the outcome.
    fn follow(
        &mut self,
        world: &mut World,
        service: &NavigationService,
        entity: Entity,
        config: NavigationAgent,
        query_work: &mut usize,
    ) -> Result<()> {
        let frame = origin(world);
        let position = world_pose(world, entity)?.2;
        let controlled = world.get::<CharacterController3D>(entity).is_some();
        let previous = self.followers.remove(&entity);
        let mut motion = previous.as_ref().map(|f| f.motion).unwrap_or_default();
        if std::mem::take(&mut motion.driving) {
            set_velocity(world, entity, Vec3::ZERO);
        }
        let mut follower = Follower {
            agent: engine_navigation::Agent::new(position).map_err(mapped)?,
            notified: config.waypoints.is_empty(),
            frame,
            motion,
            revision: 0,
            waiting: false,
            deferred_since: None,
            route_points: 0,
            links: Vec::new(),
            reported: 0,
            crowd: previous.and_then(|f| f.crowd),
            config,
        };
        if follower.config.navmesh.is_some() {
            route(
                world,
                service,
                entity,
                &mut follower,
                controlled,
                query_work,
            )?;
        } else {
            let points = follower
                .config
                .waypoints
                .iter()
                .map(|w| Vec3::from(reframe(*w, [0.0; 3], frame)))
                .collect();
            follower.set_path(points, false)?;
        }
        self.join_crowd(&mut follower, controlled)?;
        self.followers.insert(entity, follower);
        Ok(())
    }
    /// Replans a routed follower whose overlay changed since it planned.
    fn replan(
        &mut self,
        world: &mut World,
        service: &NavigationService,
        entity: Entity,
        query_work: &mut usize,
    ) -> Result<()> {
        let Some(follower) = self.followers.get_mut(&entity) else {
            return Ok(());
        };
        let (Some(id), Some(target)) = (&follower.config.navmesh, follower.config.target) else {
            return Ok(());
        };
        let Some(revision) = service.map(id).map(|m| m.overlay.revision()) else {
            return Ok(());
        };
        if revision == follower.revision || follower.on_link() {
            return Ok(());
        }
        let walking = !follower.agent.arrived() || follower.waiting;
        let failed = follower.agent.path().is_empty();
        if !walking && !failed {
            follower.revision = revision;
            return Ok(());
        }
        let controlled = world.get::<CharacterController3D>(entity).is_some();
        if controlled {
            let at = world_pose(world, entity)?.2;
            follower
                .agent
                .set_position(Vec3::from(reframe(
                    at.to_array(),
                    origin(world),
                    follower.frame,
                )))
                .map_err(mapped)?;
        }
        let position = follower.agent.position();
        let start = reframe(position.to_array(), follower.frame, [0.0; 3]);
        let id = id.clone();
        let planned = plan(
            service,
            &id,
            start,
            &follower.config,
            follower.frame,
            query_work,
        )?;
        if planned.is_some() {
            follower.revision = revision;
            follower.deferred_since = None;
        } else {
            follower.deferred_since.get_or_insert(self.sync_index);
        }
        follower.waiting = planned.is_none() && walking;
        match planned {
            Some(Plan::Path {
                mut points,
                polygons,
                mut links,
            }) => {
                points.insert(0, position);
                shift(&mut links);
                follower.set_path(points, controlled)?;
                follower.links = links;
                follower.reported = 0;
                follower.notified = false;
                emit(
                    world,
                    entity,
                    None,
                    "navigation.repathed",
                    serde_json::json!({"target":target,"polygons":polygons,"reason":"invalidated"}),
                )?;
            }
            invalid if walking => {
                follower.halt(world, entity)?;
                if let Some(Plan::Failed(reason)) = invalid {
                    let reason = if reason == "unreachable" {
                        "blocked"
                    } else {
                        reason
                    };
                    emit(
                        world,
                        entity,
                        None,
                        "navigation.failed",
                        serde_json::json!({"target":target,"reason":reason}),
                    )?;
                }
            }
            _ => {}
        }
        if let Some((mesh, crowd_id, base)) = &mut follower.crowd
            && let Some(crowd) = self.crowds.get_mut(mesh)
        {
            *base = follower.agent.next_index();
            crowd
                .set_path(*crowd_id, absolute_path(&follower.agent, follower.frame))
                .map_err(mapped)?;
        }
        Ok(())
    }
    /// Enters, updates or leaves the avoidance crowd according to the configuration.
    fn join_crowd(&mut self, follower: &mut Follower, controlled: bool) -> Result<()> {
        let mesh = follower
            .config
            .navmesh
            .clone()
            .filter(|_| follower.config.avoidance && !controlled);
        let Some(mesh) = mesh else {
            self.leave_crowd(follower.crowd.take().as_ref());
            return Ok(());
        };
        if follower.crowd.as_ref().is_some_and(|c| c.0 != mesh) {
            self.leave_crowd(follower.crowd.take().as_ref());
        }
        if !self.crowds.contains_key(&mesh) {
            let crowd = Crowd::new(CrowdSettings {
                max_agents: 1024,
                ..Default::default()
            })
            .map_err(mapped)?;
            self.crowds.insert(mesh.clone(), crowd);
        }
        #[allow(clippy::expect_used)] // Invariant: inserted above when it was missing.
        let crowd = self.crowds.get_mut(&mesh).expect("crowd inserted");
        let radius = follower.config.radius.unwrap_or(DEFAULT_AVOIDANCE_RADIUS);
        let speed = follower.config.speed.min(1000.);
        let position = Vec3::from(reframe(
            follower.agent.position().to_array(),
            follower.frame,
            [0.0; 3],
        ));
        let id = match follower.crowd.take() {
            Some((_, id, _)) => {
                crowd.set_agent_params(id, radius, speed).map_err(mapped)?;
                crowd.teleport(id, position).map_err(mapped)?;
                id
            }
            None => crowd
                .add_agent(AgentDesc {
                    position,
                    radius,
                    max_speed: speed,
                    arrival_radius: CONTROLLER_TOLERANCE,
                })
                .map_err(mapped)?,
        };
        crowd
            .set_path(id, absolute_path(&follower.agent, follower.frame))
            .map_err(mapped)?;
        follower.crowd = Some((mesh, id, follower.agent.next_index()));
        Ok(())
    }
    pub fn step(&mut self, world: &mut World, service: &NavigationService, dt: f32) -> Result<()> {
        self.step_crowds(dt)?;
        let current = origin(world);
        for (e, follower) in &mut self.followers {
            if world.get::<CharacterController3D>(*e).is_some() {
                let at = world_pose(world, *e)?.2.to_array();
                let at = Vec3::from(reframe(at, current, follower.frame));
                if !follower.agent.path().is_empty() && !follower.notified {
                    let velocity = follower.steer(at, dt)?;
                    follower.motion.driving = velocity != Vec3::ZERO;
                    set_velocity(world, *e, velocity);
                }
            } else {
                if follower.crowd.is_none() {
                    follower.walk(dt)?;
                }
                let walked = follower.agent.position().to_array();
                let position = reframe(walked, follower.frame, current);
                crate::transforms::set_world_position(world, *e, position)?;
            }
            report_links(world, service, *e, follower)?;
            if follower.agent.arrived() && !follower.notified {
                let walked = follower.agent.position().to_array();
                let position = reframe(walked, follower.frame, current);
                let absolute: [f64; 3] =
                    std::array::from_fn(|i| f64::from(walked[i]) + follower.frame[i]);
                emit(
                    world,
                    *e,
                    None,
                    "navigation.arrived",
                    serde_json::json!({"position":position,"absolute":absolute}),
                )?;
                follower.notified = true;
            }
        }
        Ok(())
    }
    /// Moves every avoiding follower: ORCA picks the velocity, the limits bound the speed.
    fn step_crowds(&mut self, dt: f32) -> Result<()> {
        let step = dt.clamp(1e-4, 1.);
        for follower in self.followers.values_mut() {
            let Some((mesh, id, _)) = follower.crowd.clone() else {
                continue;
            };
            follower.motion.speed = if follower.agent.path().is_empty() {
                0.
            } else {
                let remaining = follower.remaining(follower.agent.position(), true);
                follower.profile(remaining, step, CONTROLLER_TOLERANCE)
            };
            if let Some(crowd) = self.crowds.get_mut(&mesh) {
                let radius = follower.config.radius.unwrap_or(DEFAULT_AVOIDANCE_RADIUS);
                crowd
                    .set_agent_params(id, radius, follower.motion.speed.min(1000.))
                    .map_err(mapped)?;
            }
        }
        if dt > 0. {
            for crowd in self.crowds.values_mut() {
                crowd.step(step, None).map_err(mapped)?;
            }
        }
        for follower in self.followers.values_mut() {
            let Some((mesh, id, base)) = &follower.crowd else {
                continue;
            };
            let Some(crowd) = self.crowds.get_mut(mesh) else {
                continue;
            };
            if follower.agent.path().is_empty() {
                // Contact resolution can still push a zero-speed crowd member.
                let at = reframe(
                    follower.agent.position().to_array(),
                    follower.frame,
                    [0.; 3],
                );
                crowd.teleport(*id, Vec3::from(at)).map_err(mapped)?;
                continue;
            }
            let Some(view) = crowd.agent(*id) else {
                continue;
            };
            let position = reframe(view.position.to_array(), [0.0; 3], follower.frame);
            follower
                .agent
                .set_position(Vec3::from(position))
                .map_err(mapped)?;
            // The crowd path starts at `base`; a finished one is cleared by the crowd.
            let total = follower.agent.path().len();
            let done = total.saturating_sub(view.waypoints_remaining).max(*base);
            while follower.agent.next_index() < done {
                follower.agent.skip_waypoint();
            }
        }
        Ok(())
    }
}
/// Plans the route of a new follower and reports the outcome.
fn route(
    world: &mut World,
    service: &NavigationService,
    entity: Entity,
    follower: &mut Follower,
    controlled: bool,
    query_work: &mut usize,
) -> Result<()> {
    let (Some(id), Some(target)) = (follower.config.navmesh.clone(), follower.config.target) else {
        return Ok(());
    };
    let position = follower.agent.position();
    let start = reframe(position.to_array(), follower.frame, [0.0; 3]);
    follower.revision = service.map(&id).map_or(0, |m| m.overlay.revision());
    let planned = plan(
        service,
        &id,
        start,
        &follower.config,
        follower.frame,
        query_work,
    )?;
    match planned.unwrap_or(Plan::Failed("budget_exceeded")) {
        Plan::Path {
            mut points,
            polygons,
            mut links,
        } => {
            if controlled {
                // Physics owns the pose: walk to the path instead of snapping to it.
                points.insert(0, position);
                shift(&mut links);
            } else if let Some(&first) = points.first() {
                // Nearest queries may project a distant authored pose onto a floor.
                // Snap before following so the unvalidated connector is never walked.
                crate::transforms::set_world_position(world, entity, first.to_array())?;
                follower.agent = engine_navigation::Agent::new(first).map_err(mapped)?;
            }
            follower.set_path(points, controlled)?;
            follower.links = links;
            follower.notified = false;
            emit(
                world,
                entity,
                None,
                "navigation.repathed",
                serde_json::json!({"target":target,"polygons":polygons}),
            )
        }
        Plan::Failed(reason) => emit(
            world,
            entity,
            None,
            "navigation.failed",
            serde_json::json!({"target":target,"reason":reason}),
        ),
    }
}
/// Accounts for a point inserted ahead of the route.
fn shift(links: &mut [RouteLink]) {
    for l in links {
        l.entry_index += 1;
        l.exit_index += 1;
    }
}
/// The waypoints still ahead, in mesh (absolute) coordinates.
fn absolute_path(agent: &engine_navigation::Agent, frame: [f64; 3]) -> Vec<Vec3> {
    agent.path()[agent.next_index()..]
        .iter()
        .map(|p| Vec3::from(reframe(p.to_array(), frame, [0.0; 3])))
        .collect()
}
/// Searches `mesh` for the agent's route from `start`, within the sync's query budget.
/// `None` defers work that did not fit, distinct from a completed search that exhausted its own limit.
fn plan(
    service: &NavigationService,
    mesh: &str,
    start: [f32; 3],
    config: &NavigationAgent,
    frame: [f64; 3],
    query_work: &mut usize,
) -> Result<Option<Plan>> {
    let query = config.query;
    query.validate().map_err(mapped)?;
    let Some(map) = service.map(mesh) else {
        return Err(invalid("Unknown navigation mesh"));
    };
    let work = map.mesh.polygon_count() * 2 + query.max_expansions;
    if *query_work + work > 1_000_000 {
        return Ok(None);
    }
    *query_work += work;
    let target = config
        .target
        .ok_or_else(|| invalid("Missing navigation target"))?;
    let route = map
        .mesh
        .find_route_filtered(
            start,
            target,
            query,
            Some(&map.overlay),
            &config.filter,
            false,
        )
        .map_err(mapped)?
        .route;
    Ok(Some(match route.path {
        NavPath::Reached { points, polygons } => Plan::Path {
            points: points
                .into_iter()
                .map(|p| Vec3::from(reframe(p, [0.0; 3], frame)))
                .collect(),
            polygons,
            links: route.links,
        },
        NavPath::Unreachable => Plan::Failed("unreachable"),
        NavPath::BudgetExceeded => Plan::Failed("budget_exceeded"),
    }))
}
/// Emits `navigation.link_entered`/`link_exited` as the follower passes a link's ends.
fn report_links(
    world: &mut World,
    service: &NavigationService,
    entity: Entity,
    follower: &mut Follower,
) -> Result<()> {
    let Some(mesh) = follower.config.navmesh.as_deref() else {
        return Ok(());
    };
    while let Some(link) = follower.links.get(follower.reported / 2) {
        let exiting = follower.reported % 2 == 1;
        let index = if exiting {
            link.exit_index
        } else {
            link.entry_index
        };
        if follower.agent.next_index().min(follower.route_points) <= index {
            break;
        }
        let authored = service
            .link_entity(mesh, link.link)
            .and_then(|e| world.get::<crate::runtime::AuthoredId>(e))
            .map(|a| a.id.clone());
        let name = if exiting {
            "navigation.link_exited"
        } else {
            "navigation.link_entered"
        };
        emit(
            world,
            entity,
            None,
            name,
            serde_json::json!({"link":authored}),
        )?;
        follower.reported += 1;
    }
    Ok(())
}
