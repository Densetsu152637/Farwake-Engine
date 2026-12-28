//! Scene meshes, query cache and authored obstacle and link synchronization.
use super::*;
use engine_navigation::{DynamicShape, LinkId, NavOverlay, ObstacleId, OffMeshLinkDesc};
use std::collections::VecDeque;
use std::sync::Arc;

const MAX_MESHES: usize = 16;
const MAX_POLYGONS: usize = 262_144;
const MAX_OBSTACLES: usize = 256;
const MAX_LINKS: usize = 256;
/// Meshes kept for queries although no component names them.
const MAX_QUERIED: usize = 4;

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
    let result = service
        .sync(world)
        .and_then(|()| service.query(world, mesh));
    world.insert_resource(service);
    result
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
    fn query(&mut self, world: &World, id: &str) -> Result<NavigationMap> {
        let cached = self.maps.contains_key(id);
        self.load(world, id)?;
        // Only completed loads enter the query queue. Active meshes need no
        // queue entry and always take priority over query-only snapshots.
        if !cached || self.queried.iter().any(|q| q == id) {
            self.queried.retain(|q| q != id);
            self.queried.push_back(id.to_owned());
            if self.queried.len() > MAX_QUERIED
                && let Some(oldest) = self.queried.pop_front()
            {
                self.maps.remove(&oldest);
            }
        }
        self.map(id)
            .cloned()
            .ok_or_else(|| invalid("Unknown navigation mesh"))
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
        self.queried.retain(|id| !used.contains(id));
        self.maps
            .retain(|id, _| used.contains(id) || self.queried.contains(id));
        for id in &used {
            self.load(world, id)?;
        }
        self.remove_gone(&obstacles, &links);
        self.sync_obstacles(world, &obstacles)?;
        self.sync_links(world, &links)
    }
    fn load(&mut self, world: &World, id: &str) -> Result<()> {
        if self.maps.contains_key(id) {
            return Ok(());
        }
        if self.maps.len().saturating_sub(self.queried.len()) >= MAX_MESHES {
            return Err(invalid("Navigation mesh cache capacity exceeded"));
        }
        let project = &world.resource::<crate::runtime::ProjectResource>().0;
        let mesh = load_navmesh(project, id)?;
        // Check both budgets without touching a usable snapshot on a failed load.
        let mut polygons = mesh.polygon_count()
            + self
                .maps
                .values()
                .map(|m| m.mesh.polygon_count())
                .sum::<usize>();
        let mut evict = 0;
        for key in &self.queried {
            if self.maps.len() - evict < MAX_MESHES && polygons <= MAX_POLYGONS {
                break;
            }
            if let Some(map) = self.maps.get(key) {
                polygons -= map.mesh.polygon_count();
                evict += 1;
            }
        }
        if polygons > MAX_POLYGONS {
            return Err(invalid("Navigation cached polygon capacity exceeded"));
        }
        for key in self.queried.drain(..evict) {
            self.maps.remove(&key);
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
            let position = Vec3::from(reframe(
                world_pose(world, *e)?.2.to_array(),
                origin(world),
                [0.; 3],
            ));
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
            let position = Vec3::from(reframe(
                world_pose(world, *e)?.2.to_array(),
                origin(world),
                [0.; 3],
            ));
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
