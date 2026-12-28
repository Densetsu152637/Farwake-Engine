//! The one navigation service: per navmesh the baked mesh and the overlay of carved and
//! cost-raising obstacles and off-mesh links, shared by `engine.NavigationAgent` followers
//! (move_to, smart objects), crowd agents and environment queries.
use super::physics::CharacterController3D;
use super::*;
use crate::runtime::WorldOrigin;
use engine_navigation::{
    AgentDesc, AgentId, Crowd, CrowdSettings, DynamicShape, LinkId, NavOverlay, ObstacleId,
    OffMeshLinkDesc, RouteLink,
};
use std::collections::VecDeque;
use std::sync::Arc;

const MAX_MESHES: usize = 16;
const MAX_POLYGONS: usize = 262_144;
const MAX_OBSTACLES: usize = 256;
const MAX_LINKS: usize = 256;
/// Meshes kept for queries although no component names them.
const MAX_QUERIED: usize = 4;
const DEFAULT_AVOIDANCE_RADIUS: f32 = 0.4;
/// How close (XZ) a character controller must get to a waypoint.
const CONTROLLER_TOLERANCE: f32 = 0.05;

/// A snapshot of one navigation mesh and the overlay every route on it honours.
#[derive(Clone, Debug)]
pub struct NavigationMap {
    /// The baked mesh.
    pub mesh: Arc<NavMesh>,
    /// Carving, cost obstacles and off-mesh links.
    pub overlay: Arc<NavOverlay>,
}
struct Placed<C> {
    mesh: String,
    id: u32,
    config: C,
    position: Vec3,
}
/// Meshes, obstacles and links of the running scene; a world resource.
#[derive(Resource, Default)]
pub struct NavigationService {
    maps: BTreeMap<String, NavigationMap>,
    obstacles: BTreeMap<Entity, Placed<NavigationObstacle>>,
    links: BTreeMap<Entity, Placed<OffMeshLink>>,
    queried: VecDeque<String>,
    next_id: u32,
}
/// The current mesh and overlay of `mesh`, after mirroring the authored obstacles and links.
///
/// # Errors
/// The asset, load and bake errors, and `simulation.invalid` for invalid obstacles or links
/// or an exhausted mesh budget.
///
/// # Panics
/// Panics if the mesh has to be loaded and the world has no `ProjectResource`.
pub fn navigation_map(world: &mut World, mesh: &str) -> Result<NavigationMap> {
    let mut service = world
        .remove_resource::<NavigationService>()
        .unwrap_or_default();
    let previous = service.queried.clone();
    if let Some(i) = service.queried.iter().position(|q| q == mesh) {
        service.queried.remove(i);
    }
    service.queried.push_back(mesh.to_owned());
    if service.queried.len() > MAX_QUERIED {
        service.queried.pop_front();
    }
    let result = service.sync(world).and_then(|()| match service.map(mesh) {
        Some(map) => Ok(map.clone()),
        // The sync dropped it; loading again names the reason.
        None => service.load(world, mesh).and_then(|()| {
            service
                .map(mesh)
                .cloned()
                .ok_or_else(|| invalid("Unknown navigation mesh"))
        }),
    });
    // Every later step loads the queried meshes, so one that did not load must not stay.
    if service.map(mesh).is_none() {
        service.queried = previous;
    }
    world.insert_resource(service);
    result
}
fn finite_in(v: f32, lo: f32, hi: f32) -> bool {
    v.is_finite() && (lo..=hi).contains(&v)
}
fn check_authored(
    obstacles: &BTreeMap<Entity, NavigationObstacle>,
    links: &BTreeMap<Entity, OffMeshLink>,
) -> Result<()> {
    if obstacles.len() > MAX_OBSTACLES || links.len() > MAX_LINKS {
        return Err(invalid("Crowd capacity exceeded"));
    }
    for c in obstacles.values() {
        let ok = c.half_extents.iter().all(|v| finite_in(*v, 0., 10_000.))
            && finite_in(c.radius, 0., 10_000.)
            && finite_in(c.half_height, 0., 10_000.)
            && c.cost.is_none_or(|v| finite_in(v, 1., 1000.));
        if !ok {
            return Err(invalid("Invalid navigation obstacle configuration"));
        }
    }
    for c in links.values() {
        if c.end.iter().any(|v| !v.is_finite())
            || !finite_in(c.cost, 0., 1e6)
            || !finite_in(c.snap_distance, 0., 100.)
        {
            return Err(invalid("Invalid off-mesh link configuration"));
        }
    }
    Ok(())
}
fn shape(c: &NavigationObstacle, position: Vec3) -> DynamicShape {
    match c.shape {
        ObstacleShape::Box => DynamicShape::Box {
            min: (position - Vec3::from(c.half_extents)).to_array(),
            max: (position + Vec3::from(c.half_extents)).to_array(),
        },
        ObstacleShape::Cylinder => DynamicShape::Cylinder {
            base: (position - Vec3::Y * c.half_height).to_array(),
            radius: c.radius,
            height: c.half_height * 2.,
        },
    }
}
impl NavigationService {
    /// The loaded map of `mesh`.
    pub fn map(&self, mesh: &str) -> Option<&NavigationMap> {
        self.maps.get(mesh)
    }
    /// The entity whose `engine.OffMeshLink` is link `link` of `mesh`.
    pub fn link_entity(&self, mesh: &str, link: LinkId) -> Option<Entity> {
        self.links
            .iter()
            .find(|(_, s)| s.mesh == mesh && s.id == link)
            .map(|(e, _)| *e)
    }
    fn fresh_id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }
    /// Loads every referenced mesh and mirrors the authored obstacles and links into it.
    pub(super) fn sync(&mut self, world: &mut World) -> Result<()> {
        let obstacles = crate::walk::cloned::<NavigationObstacle>(world);
        let links = crate::walk::cloned::<OffMeshLink>(world);
        check_authored(&obstacles, &links)?;
        let agents = crate::walk::cloned::<NavigationAgent>(world);
        let crowd = crate::walk::cloned::<CrowdAgent>(world);
        let formations = crate::walk::cloned::<Formation>(world);
        let used: BTreeSet<String> = agents
            .values()
            .filter_map(|c| c.navmesh.clone())
            .chain(crowd.values().filter_map(|c| c.navmesh.clone()))
            .chain(formations.values().filter_map(|c| c.navmesh.clone()))
            .chain(
                obstacles
                    .values()
                    .filter(|c| c.enabled)
                    .filter_map(|c| c.navmesh.clone()),
            )
            .chain(links.values().filter_map(|c| c.navmesh.clone()))
            .collect();
        self.maps
            .retain(|id, _| used.contains(id) || self.queried.contains(id));
        for id in &used {
            self.load(world, id)?;
        }
        // A mesh only a query names is forgotten when it cannot load, so it fails that
        // query alone and no later sync.
        for id in self.queried.clone() {
            if self.load(world, &id).is_err() {
                self.queried.retain(|q| *q != id);
            }
        }
        self.remove_gone(&obstacles, &links);
        self.sync_obstacles(world, &obstacles)?;
        self.sync_links(world, &links)
    }
    fn load(&mut self, world: &World, id: &str) -> Result<()> {
        if self.maps.contains_key(id) {
            return Ok(());
        }
        if self.maps.len() >= MAX_MESHES {
            return Err(invalid("Navigation mesh cache capacity exceeded"));
        }
        let project = &world.resource::<crate::runtime::ProjectResource>().0;
        let mesh = load_navmesh(project, id)?;
        let cached: usize = self.maps.values().map(|m| m.mesh.polygon_count()).sum();
        if cached + mesh.polygon_count() > MAX_POLYGONS {
            return Err(invalid("Navigation cached polygon capacity exceeded"));
        }
        let overlay = Arc::new(NavOverlay::new(&mesh));
        self.maps
            .insert(id.to_owned(), NavigationMap { mesh, overlay });
        Ok(())
    }
    fn remove_gone(
        &mut self,
        obstacles: &BTreeMap<Entity, NavigationObstacle>,
        links: &BTreeMap<Entity, OffMeshLink>,
    ) {
        let maps = &mut self.maps;
        self.obstacles.retain(|e, s| {
            let keep = obstacles
                .get(e)
                .is_some_and(|c| c.enabled && c.navmesh.as_deref() == Some(s.mesh.as_str()));
            if !keep && let Some(map) = maps.get_mut(&s.mesh) {
                Arc::make_mut(&mut map.overlay).remove_obstacle(s.id);
            }
            keep
        });
        self.links.retain(|e, s| {
            let keep = links
                .get(e)
                .is_some_and(|c| c.navmesh.as_deref() == Some(s.mesh.as_str()));
            if !keep && let Some(map) = maps.get_mut(&s.mesh) {
                Arc::make_mut(&mut map.overlay).remove_link(s.id);
            }
            keep
        });
    }
    fn sync_obstacles(
        &mut self,
        world: &World,
        obstacles: &BTreeMap<Entity, NavigationObstacle>,
    ) -> Result<()> {
        for (e, c) in obstacles {
            let (Some(mesh), true) = (&c.navmesh, c.enabled) else {
                continue;
            };
            let position = world_pose(world, *e)?.2;
            if self
                .obstacles
                .get(e)
                .is_some_and(|s| s.config == *c && s.position == position)
            {
                continue;
            }
            let id: ObstacleId = match self.obstacles.get(e) {
                Some(s) => s.id,
                None => self.fresh_id(),
            };
            if let Some(map) = self.maps.get_mut(mesh) {
                let overlay = Arc::make_mut(&mut map.overlay);
                match c.cost {
                    Some(cost) => {
                        overlay.set_cost_obstacle(&map.mesh, id, shape(c, position), cost)
                    }
                    None => overlay.set_obstacle(&map.mesh, id, shape(c, position)),
                }
                .map_err(mapped)?;
            }
            self.obstacles.insert(
                *e,
                Placed {
                    mesh: mesh.clone(),
                    id,
                    config: c.clone(),
                    position,
                },
            );
        }
        Ok(())
    }
    fn sync_links(&mut self, world: &World, links: &BTreeMap<Entity, OffMeshLink>) -> Result<()> {
        for (e, c) in links {
            let Some(mesh) = &c.navmesh else { continue };
            let position = world_pose(world, *e)?.2;
            if self
                .links
                .get(e)
                .is_some_and(|s| s.config == *c && s.position == position)
            {
                continue;
            }
            let id: LinkId = match self.links.get(e) {
                Some(s) => s.id,
                None => self.fresh_id(),
            };
            let desc = OffMeshLinkDesc {
                start: position.to_array(),
                end: c.end,
                cost: c.cost,
                bidirectional: c.bidirectional,
                enabled: c.enabled,
                snap_distance: c.snap_distance,
            };
            if let Some(map) = self.maps.get_mut(mesh) {
                Arc::make_mut(&mut map.overlay)
                    .set_link(&map.mesh, id, desc)
                    .map_err(mapped)?;
            }
            self.links.insert(
                *e,
                Placed {
                    mesh: mesh.clone(),
                    id,
                    config: c.clone(),
                    position,
                },
            );
        }
        Ok(())
    }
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
impl Follower {
    fn limited(&self) -> bool {
        let c = &self.config;
        c.acceleration.is_some()
            || c.deceleration.is_some()
            || c.turn_rate.is_some()
            || c.stopping_distance.is_some()
    }
    fn on_link(&self) -> bool {
        let next = self.agent.next_index();
        self.links
            .iter()
            .any(|l| next > l.entry_index && next <= l.exit_index)
    }
    /// Path length still to walk before the agent stops; `flat` measures on XZ only.
    fn remaining(&self, from: Vec3, flat: bool) -> f32 {
        let mut previous = from;
        let mut length = 0.;
        for &p in &self.agent.path()[self.agent.next_index()..] {
            let mut delta = p - previous;
            if flat {
                delta.y = 0.;
            }
            length += delta.length();
            previous = p;
        }
        (length - self.config.stopping_distance.unwrap_or(0.)).max(0.)
    }
    /// The speed after `dt` under the acceleration and braking limits.
    fn profile(&self, remaining: f32, dt: f32) -> f32 {
        let mut target = self.config.speed;
        if let Some(d) = self.config.deceleration {
            target = target.min((2. * d * remaining).sqrt());
        }
        let v = self.motion.speed;
        let mut next = match self.config.acceleration {
            Some(a) => target.min(v + a * dt),
            None => target,
        };
        if let Some(d) = self.config.deceleration {
            next = next.max(v - d * dt).min(self.config.speed);
        }
        next.max(0.)
    }
    /// Turns towards `wanted` (XZ) at the turn rate; false while still turning.
    fn turn(&mut self, wanted: Vec3, dt: f32) -> bool {
        let Some(wanted) = Vec3::new(wanted.x, 0., wanted.z).try_normalize() else {
            return true;
        };
        let (Some(rate), Some(heading)) = (self.config.turn_rate, self.motion.heading) else {
            self.motion.heading = Some(wanted);
            return true;
        };
        let angle = heading.angle_between(wanted);
        let step = rate.to_radians() * dt;
        if angle <= step + 1e-4 {
            self.motion.heading = Some(wanted);
            return true;
        }
        let sign = if heading.cross(wanted).y < 0. {
            -1.
        } else {
            1.
        };
        self.motion.heading = Some(Quat::from_rotation_y(sign * step) * heading);
        false
    }
    /// Walks one tick within the kinematic limits.
    fn walk(&mut self, dt: f32) -> Result<()> {
        if !self.limited() {
            self.agent.advance(dt, self.config.speed).map_err(mapped)?;
            return Ok(());
        }
        let position = self.agent.position();
        while self
            .agent
            .target()
            .is_some_and(|t| t.distance(position) < 1e-5)
        {
            self.agent.skip_waypoint();
        }
        let remaining = self.remaining(position, false);
        let Some(target) = self.agent.target() else {
            self.motion.speed = 0.;
            return Ok(());
        };
        if remaining <= 1e-3 {
            return self.stop();
        }
        if !self.turn(target - position, dt) {
            self.motion.speed = 0.;
            return Ok(());
        }
        self.motion.speed = self.profile(remaining, dt);
        let mut step = (self.motion.speed * dt).min(remaining);
        if self.config.turn_rate.is_some() {
            step = step.min(target.distance(position));
        }
        // One second at `step` units per second moves exactly `step` along the path.
        self.agent.advance(1., step).map_err(mapped)?;
        if self.remaining(self.agent.position(), false) <= 1e-3 {
            self.stop()?;
        }
        Ok(())
    }
    /// Ends the path where the agent stands.
    fn stop(&mut self) -> Result<()> {
        while !self.agent.arrived() {
            self.agent.skip_waypoint();
        }
        self.motion.speed = 0.;
        Ok(())
    }
    /// Steers a character controller along the path: returns its `desired_velocity`.
    fn steer(&mut self, position: Vec3, dt: f32) -> Result<Vec3> {
        self.agent.set_position(position).map_err(mapped)?;
        let passing = CONTROLLER_TOLERANCE.max(self.motion.speed * dt);
        while let Some(t) = self.agent.target() {
            // Intermediate waypoints may be rounded off; the goal is approached closely.
            let last = self.agent.next_index() + 1 == self.agent.path().len();
            let reach = if last { CONTROLLER_TOLERANCE } else { passing };
            if (t.x - position.x).hypot(t.z - position.z) > reach {
                break;
            }
            self.agent.skip_waypoint();
        }
        let remaining = self.remaining(position, true);
        let Some(target) = self.agent.target() else {
            self.motion.speed = 0.;
            return Ok(Vec3::ZERO);
        };
        if remaining <= CONTROLLER_TOLERANCE {
            self.stop()?;
            return Ok(Vec3::ZERO);
        }
        let delta = Vec3::new(target.x - position.x, 0., target.z - position.z);
        if !self.turn(delta, dt) {
            self.motion.speed = 0.;
            return Ok(Vec3::ZERO);
        }
        self.motion.speed = self.profile(remaining, dt);
        let speed = self.motion.speed.min(delta.length() / dt.max(1e-4));
        Ok(delta.normalize_or_zero() * speed)
    }
}
fn origin(world: &World) -> [f64; 3] {
    world
        .get_resource::<WorldOrigin>()
        .map_or([0.0; 3], |o| o.offset)
}
/// `point` (in the frame `from`) expressed in the frame `to`, rounded once.
fn reframe(point: [f32; 3], from: [f64; 3], to: [f64; 3]) -> [f32; 3] {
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
        let mut query_work = 0usize;
        // New and edited agents plan first; replans then take what is left of the query
        // budget, the longest waiting first, so none is starved by entity order.
        let mut stale = Vec::new();
        for (entity, config) in configs {
            match self.followers.get(&entity) {
                Some(f) if f.config == config => stale.push((f.revision, entity)),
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
            follower.agent.set_path(points).map_err(mapped)?;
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
        let walking = !follower.agent.arrived();
        let failed = follower.agent.path().is_empty();
        if !walking && !failed {
            follower.revision = revision;
            return Ok(());
        }
        let position = follower.agent.position();
        let start = reframe(position.to_array(), follower.frame, [0.0; 3]);
        let id = id.clone();
        match plan(
            service,
            &id,
            start,
            &follower.config,
            follower.frame,
            query_work,
        )? {
            Plan::Path {
                mut points,
                polygons,
                mut links,
            } => {
                points.insert(0, position);
                shift(&mut links);
                follower.agent.set_path(points).map_err(mapped)?;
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
            // Out of query budget: keep the old path and try again next sync.
            Plan::Failed("budget_exceeded") => return Ok(()),
            Plan::Failed(_) => {
                if walking {
                    follower.agent.set_path(Vec::new()).map_err(mapped)?;
                    follower.links.clear();
                    follower.notified = true;
                    // The stopped follower is not steered again, so stop its controller.
                    if std::mem::take(&mut follower.motion.driving) {
                        set_velocity(world, entity, Vec3::ZERO);
                    }
                    emit(
                        world,
                        entity,
                        None,
                        "navigation.failed",
                        serde_json::json!({"target":target,"reason":"blocked"}),
                    )?;
                }
            }
        }
        follower.revision = revision;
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
                    arrival_radius: follower
                        .config
                        .stopping_distance
                        .unwrap_or(0.)
                        .clamp(CONTROLLER_TOLERANCE, 100.),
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
            let remaining = follower.remaining(follower.agent.position(), false);
            follower.motion.speed = follower.profile(remaining, step);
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
            let Some(view) = self.crowds.get(mesh).and_then(|c| c.agent(*id)) else {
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
    match planned {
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
            follower.agent.set_path(points).map_err(mapped)?;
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
fn plan(
    service: &NavigationService,
    mesh: &str,
    start: [f32; 3],
    config: &NavigationAgent,
    frame: [f64; 3],
    query_work: &mut usize,
) -> Result<Plan> {
    let query = config.query;
    query.validate().map_err(mapped)?;
    let Some(map) = service.map(mesh) else {
        return Err(invalid("Unknown navigation mesh"));
    };
    *query_work = query_work
        .saturating_add(map.mesh.polygon_count() * 2)
        .saturating_add(query.max_expansions);
    let Some(target) = config.target.filter(|_| *query_work <= 1_000_000) else {
        return Ok(Plan::Failed("budget_exceeded"));
    };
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
    Ok(match route.path {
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
    })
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
        if follower.agent.next_index() <= index {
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
