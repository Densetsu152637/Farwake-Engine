//! Shared navigation asset service for native callers, runtime agents and MCP.
use super::errors::{invalid, mapped};
use super::physics::{Motion, PhysicsBody3D, Shape};
use crate::{Result, SceneEntity};
pub use engine_navigation::{
    AreaCost, AreaDefinition, AreaVolume, BakeInput, BakeSettings, GeneratedLink, LinkGeneration,
    LinkKind, NavFilter, NavLocation, NavMesh, NavOverlay, NavPath, Obstacle, QuerySettings,
};
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Persist source geometry/settings, never trusted adjacency. Loading revalidates and bakes.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NavMeshDocument {
    /// Format version.
    pub version: u32,
    /// Input geometry and bake settings.
    pub input: BakeInput,
}
impl NavMeshDocument {
    /// Bakes the navmesh.
    ///
    /// # Errors
    /// Returns `simulation.invalid` when the version is unsupported or the bake fails.
    pub fn bake(&self) -> Result<Arc<NavMesh>> {
        if self.version != 1 {
            return Err(invalid("Unsupported navigation document version"));
        }
        engine_navigation::bake(&self.input)
            .map(Arc::new)
            .map_err(mapped)
    }
}
/// Mesh assets are explicit world-space floors; callers bake transforms into positions.
///
/// # Errors
/// The asset, load and bake errors, and `simulation.invalid` when the source geometry is too large.
pub fn navigation_from_meshes(
    project: &crate::Project,
    assets: &[String],
    settings: BakeSettings,
    obstacles: Vec<Obstacle>,
) -> Result<NavMeshDocument> {
    if assets.is_empty() || assets.len() > 128 {
        return Err(invalid("Navigation requires 1-128 mesh assets"));
    }
    let mut vertices = Vec::new();
    let mut triangles = Vec::new();
    for id in assets {
        project.require_asset(id, "mesh")?;
        let mesh = crate::content::load_mesh(&project.resolve_asset(id)?)?;
        if vertices.len() + mesh.vertices.len() > 65_536
            || triangles.len() + mesh.indices.len() / 3 > 32_768
        {
            return Err(invalid("Navigation source geometry capacity exceeded"));
        }
        let offset = vertices.len() as u32;
        vertices.extend(mesh.vertices.iter().map(|v| v.position));
        triangles.extend(
            mesh.indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| [t[0] + offset, t[1] + offset, t[2] + offset]),
        );
    }
    let document = NavMeshDocument {
        version: 1,
        input: BakeInput {
            vertices,
            triangles,
            obstacles,
            settings,
        },
    };
    document.bake()?;
    Ok(document)
}
/// Components that make an entity's geometry move or steer, so a bake leaves it out.
const MOVERS: [&str; 5] = [
    "engine.NavigationAgent",
    "engine.CrowdAgent",
    "engine.NavigationObstacle",
    "engine.OffMeshLink",
    "engine.CharacterController3D",
];
const MAX_VERTICES: usize = 65_536;
const MAX_TRIANGLES: usize = 32_768;
const MAX_OBSTACLES: usize = 4096;
/// Sides of the polygons that stand in for round colliders.
const SIDES: u32 = 12;

fn capacity() -> crate::Error {
    crate::Error::new(
        "navigation.capacity",
        "Navigation scene geometry exceeds the bake input limits",
    )
}
/// The world-space triangle soup of a scene, bounded by the bake input limits.
#[derive(Default)]
struct Soup {
    vertices: Vec<[f32; 3]>,
    triangles: Vec<[u32; 3]>,
}
enum Surface {
    Solid,
    TwoSided,
}
impl Soup {
    /// Wind solids outwards and two-sided surfaces upwards. The bake can then use
    /// downward faces for clearance without making them walkable.
    fn add(
        &mut self,
        to_world: Mat4,
        points: &[[f32; 3]],
        indices: impl IntoIterator<Item = [u32; 3]>,
        surface: Surface,
    ) -> Result<()> {
        if self.vertices.len() + points.len() > MAX_VERTICES {
            return Err(capacity());
        }
        let offset = self.vertices.len() as u32;
        let world: Vec<Vec3> = points
            .iter()
            .map(|p| to_world.transform_point3(Vec3::from(*p)))
            .collect();
        // A mirroring transform turns the winding inside out.
        let mirrored = to_world.determinant() < 0.;
        for mut t in indices {
            let Some([a, b, c]) = t
                .iter()
                .map(|&i| world.get(i as usize).copied())
                .collect::<Option<Vec<_>>>()
                .and_then(|v| <[Vec3; 3]>::try_from(v).ok())
            else {
                return Err(invalid("Navigation geometry has an invalid triangle index"));
            };
            let normal = (b - a).cross(c - a);
            if normal.length_squared() <= 1e-10 {
                continue;
            }
            let reverse = match surface {
                Surface::Solid => mirrored,
                Surface::TwoSided => normal.y < 0.,
            };
            if reverse {
                t.swap(1, 2);
            }
            if self.triangles.len() >= MAX_TRIANGLES {
                return Err(capacity());
            }
            self.triangles.push(t.map(|i| i + offset));
        }
        self.vertices.extend(world.iter().map(Vec3::to_array));
        Ok(())
    }
}
/// A closed surface of revolution around Y from rings of `(radius, height)`, bottom to top.
fn revolve(rings: &[(f32, f32)]) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let mut points = Vec::new();
    for &(radius, y) in rings {
        for i in 0..SIDES {
            let a = std::f32::consts::TAU * i as f32 / SIDES as f32;
            points.push([radius * a.cos(), y, radius * a.sin()]);
        }
    }
    let mut triangles = Vec::new();
    for ring in 0..rings.len() as u32 - 1 {
        for i in 0..SIDES {
            let j = (i + 1) % SIDES;
            let (a, b) = (ring * SIDES + i, ring * SIDES + j);
            let (c, d) = (a + SIDES, b + SIDES);
            triangles.extend([[a, c, b], [b, c, d]]);
        }
    }
    (points, triangles)
}
/// Rings of a ball of `radius` whose halves are `2 * half_height` apart (a capsule).
fn round(radius: f32, half_height: f32) -> Vec<(f32, f32)> {
    let half = SIDES / 2;
    let mut rings = Vec::new();
    for (sign, range) in [(-1., 0..=half / 2), (1., half / 2..=half)] {
        for i in range {
            let a = std::f32::consts::PI * (i as f32 / half as f32 - 0.5);
            rings.push((radius * a.cos(), radius * a.sin() + sign * half_height));
        }
    }
    rings
}
/// The faces of the convex hull of at most 64 `points`, wound outwards.
fn hull(points: &[[f32; 3]]) -> Result<Vec<[u32; 3]>> {
    if points.len() > 64 {
        return Err(capacity());
    }
    let p: Vec<Vec3> = points.iter().map(|p| Vec3::from(*p)).collect();
    let all: &[Vec3] = &p;
    let mut planes: Vec<(Vec3, f32)> = Vec::new();
    let mut triangles = Vec::new();
    for i in 0..p.len() {
        for j in i + 1..p.len() {
            for k in j + 1..p.len() {
                let Some(mut n) = (p[j] - p[i]).cross(p[k] - p[i]).try_normalize() else {
                    continue;
                };
                let side = |n: Vec3| all.iter().map(move |q| n.dot(*q - all[i]));
                if side(n).any(|d| d > 1e-4) {
                    n = -n;
                }
                let offset = n.dot(p[i]);
                if side(n).any(|d| d > 1e-4)
                    || planes
                        .iter()
                        .any(|(m, o)| m.dot(n) > 0.9999 && (o - offset).abs() < 1e-3)
                {
                    continue;
                }
                planes.push((n, offset));
                let mut face: Vec<u32> = (0..p.len() as u32)
                    .filter(|&q| (n.dot(p[q as usize]) - offset).abs() <= 1e-3)
                    .collect();
                let center = face.iter().map(|&q| p[q as usize]).sum::<Vec3>() / face.len() as f32;
                let u = (p[i] - center).normalize_or_zero();
                let v = n.cross(u);
                let angle = |q: u32| {
                    let d = p[q as usize] - center;
                    d.dot(v).atan2(d.dot(u))
                };
                face.sort_by(|a, b| angle(*a).total_cmp(&angle(*b)));
                triangles.extend(face.windows(2).skip(1).map(|w| [face[0], w[0], w[1]]));
            }
        }
    }
    Ok(triangles)
}
/// The convex shapes a body or compound part may have.
struct Convex<'a> {
    shape: Shape,
    half_extents: [f32; 3],
    radius: f32,
    half_height: f32,
    points: &'a [[f32; 3]],
}
fn add_convex(soup: &mut Soup, to_world: Mat4, c: &Convex<'_>) -> Result<()> {
    let (points, triangles) = match c.shape {
        Shape::Box => {
            let [x, y, z] = c.half_extents;
            let points: Vec<[f32; 3]> = (0..8)
                .map(|i| {
                    let pick = |bit: u32, v: f32| if i & bit == 0 { -v } else { v };
                    [pick(1, x), pick(2, y), pick(4, z)]
                })
                .collect();
            let triangles = hull(&points)?;
            (points, triangles)
        }
        Shape::Ball => revolve(&round(c.radius, 0.)),
        Shape::Capsule => revolve(&round(c.radius, c.half_height)),
        Shape::Cylinder => revolve(&[
            (0., -c.half_height),
            (c.radius, -c.half_height),
            (c.radius, c.half_height),
            (0., c.half_height),
        ]),
        Shape::ConvexHull => (c.points.to_vec(), hull(c.points)?),
        Shape::TriMesh | Shape::HeightField | Shape::Compound => {
            return Err(invalid("A compound part must be a convex shape"));
        }
    };
    soup.add(to_world, &points, triangles, Surface::Solid)
}
fn add_heightfield(soup: &mut Soup, to_world: Mat4, body: &PhysicsBody3D) -> Result<()> {
    let (rows, columns) = (body.heightfield_rows, body.heightfield_columns);
    if rows < 2 || columns < 2 || u64::from(rows) * u64::from(columns) != body.heights.len() as u64
    {
        return Err(invalid("Invalid heightfield dimensions"));
    }
    if body.heights.len() > MAX_VERTICES {
        return Err(capacity());
    }
    let cells = (rows - 1) * (columns - 1);
    if body.heightfield_holes.iter().any(|&cell| cell >= cells) {
        return Err(invalid(
            "heightfield_holes entries must index a cell of the heightfield",
        ));
    }
    let [sx, sy, sz] = body.heightfield_scale;
    let points: Vec<[f32; 3]> = body
        .heights
        .iter()
        .enumerate()
        .map(|(i, h)| {
            let (row, column) = (i as u32 / columns, i as u32 % columns);
            [
                sx * (column as f32 / (columns - 1) as f32 - 0.5),
                sy * h,
                sz * (row as f32 / (rows - 1) as f32 - 0.5),
            ]
        })
        .collect();
    let holes: std::collections::BTreeSet<u32> = body.heightfield_holes.iter().copied().collect();
    let triangles = (0..cells)
        .filter(|cell| !holes.contains(cell))
        .flat_map(|cell| {
            let a = cell / (columns - 1) * columns + cell % (columns - 1);
            let (b, c) = (a + 1, a + columns);
            [[a, c, b], [b, c, c + 1]]
        });
    soup.add(to_world, &points, triangles, Surface::TwoSided)
}
fn add_body(soup: &mut Soup, to_world: Mat4, body: &PhysicsBody3D) -> Result<()> {
    match body.shape {
        Shape::TriMesh => soup.add(
            to_world,
            &body.vertices,
            body.indices.iter().copied(),
            Surface::TwoSided,
        ),
        Shape::HeightField => add_heightfield(soup, to_world, body),
        Shape::Compound => {
            for part in &body.parts {
                let rotation = Quat::from_array(part.rotation).normalize();
                let pose = Mat4::from_rotation_translation(rotation, Vec3::from(part.position));
                add_convex(
                    soup,
                    to_world * pose,
                    &Convex {
                        shape: part.shape,
                        half_extents: part.half_extents,
                        radius: part.radius,
                        half_height: part.half_height,
                        points: &part.points,
                    },
                )?;
            }
            Ok(())
        }
        shape => add_convex(
            soup,
            to_world,
            &Convex {
                shape,
                half_extents: body.half_extents,
                radius: body.radius,
                half_height: body.half_height,
                points: &body.points,
            },
        ),
    }
}
/// The world matrix of a scene entity through its parents.
fn world_matrix<'a>(
    entities: &BTreeMap<&str, &'a SceneEntity>,
    entity: &'a SceneEntity,
) -> Result<Mat4> {
    let mut matrix = Mat4::IDENTITY;
    let mut current = Some(entity);
    for _ in 0..=256 {
        let Some(e) = current else {
            return Ok(matrix);
        };
        if let Some(t) = &e.components.transform {
            matrix = crate::transforms::local_matrix(t)? * matrix;
        }
        current = match &e.parent {
            Some(id) => Some(
                entities
                    .get(id.as_str())
                    .copied()
                    .ok_or_else(|| invalid("Missing parent"))?,
            ),
            None => None,
        };
    }
    Err(invalid("Scene parents are nested too deeply"))
}
/// Whether `entity` or one of its parents moves or steers: a mover component, or a 3D body
/// that is not fixed.
fn moves(entities: &BTreeMap<&str, &SceneEntity>, entity: &SceneEntity) -> Result<bool> {
    let mut current = Some(entity);
    // The same depth bound as `world_matrix`, which reports broken parent chains.
    for _ in 0..=256 {
        let Some(e) = current else {
            break;
        };
        let custom = &e.components.custom;
        if MOVERS.iter().any(|name| custom.contains_key(*name)) {
            return Ok(true);
        }
        if let Some(value) = custom.get("engine.PhysicsBody3D") {
            let body: PhysicsBody3D = serde_json::from_value(value.data.clone())?;
            if body.motion != Motion::Fixed {
                return Ok(true);
            }
        }
        current = e
            .parent
            .as_ref()
            .and_then(|id| entities.get(id.as_str()).copied());
    }
    Ok(false)
}
/// Collects the static geometry of the startup scene into a navigation document: the
/// colliders of `fixed` 3D bodies (sensors are ignored), and the meshes of `MeshRenderer`s
/// without a body. Moving entities (other bodies, agents, obstacles) and their children are
/// left out. The document uses `solid_walls` for steep sides and `downward_faces_block_only`
/// so solid undersides limit headroom. Meshes, trimeshes and heightfields remain two-sided.
///
/// # Errors
/// `navigation.capacity` when the geometry or `obstacles` exceed the bake input limits,
/// and the asset, component, transform and bake errors. No partial document is returned.
pub fn navigation_from_scene(
    project: &crate::Project,
    mut settings: BakeSettings,
    obstacles: Vec<Obstacle>,
) -> Result<NavMeshDocument> {
    if obstacles.len() > MAX_OBSTACLES {
        return Err(capacity());
    }
    settings.solid_walls = true;
    settings.downward_faces_block_only = true;
    let mut soup = Soup::default();
    let scene = &project.scene;
    let entities: BTreeMap<&str, &SceneEntity> =
        scene.entities.iter().map(|e| (e.id.as_str(), e)).collect();
    for entity in &scene.entities {
        if moves(&entities, entity)? {
            continue;
        }
        if let Some(value) = entity.components.custom.get("engine.PhysicsBody3D") {
            let body: PhysicsBody3D = serde_json::from_value(value.data.clone())?;
            if !body.material.sensor {
                add_body(&mut soup, world_matrix(&entities, entity)?, &body)?;
            }
        } else if let Some(renderer) = &entity.components.mesh_renderer {
            let path = project.resolve_asset_kind(&renderer.mesh, &["mesh"])?;
            let mesh = crate::content::load_mesh(&path)?;
            let points: Vec<[f32; 3]> = mesh.vertices.iter().map(|v| v.position).collect();
            let triangles = mesh.indices.as_chunks::<3>().0.iter().copied();
            let to_world = world_matrix(&entities, entity)?;
            soup.add(to_world, &points, triangles, Surface::TwoSided)?;
        }
    }
    let document = NavMeshDocument {
        version: 1,
        input: BakeInput {
            vertices: soup.vertices,
            triangles: soup.triangles,
            obstacles,
            settings,
        },
    };
    document.bake()?;
    Ok(document)
}
/// Loads the navmesh asset `id`.
///
/// # Errors
/// Returns the asset, read and parse errors, and the bake errors.
pub fn load_navmesh(project: &crate::Project, id: &str) -> Result<Arc<NavMesh>> {
    project.require_asset(id, "navigation")?;
    load_navmesh_file(
        &project.root,
        &project.require_asset(id, "navigation")?.path,
    )
}
/// Loads and bakes a navmesh file.
///
/// # Errors
/// Returns the read and parse errors, and the bake errors.
pub fn load_navmesh_file(root: &std::path::Path, path: &std::path::Path) -> Result<Arc<NavMesh>> {
    let path = crate::confined_file(root, path)?;
    engine_core::EngineApp::timed_load(
        "navigation",
        &path,
        || crate::schema::read_bounded(&path, 16 * 1024 * 1024),
        |bytes| serde_json::from_slice::<NavMeshDocument>(&bytes)?.bake(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::EngineApp;

    #[test]
    fn a_navmesh_load_records_read_and_decode_time() {
        EngineApp::set_load_timing(true);
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("nav.json"),
            r#"{"version":1,"input":{"vertices":[[0,0,0],[20,0,0],[0,0,20]],"triangles":[[0,2,1]]}}"#,
        )
        .unwrap();
        load_navmesh_file(dir.path(), std::path::Path::new("nav.json")).unwrap();

        let path = crate::confined_file(dir.path(), std::path::Path::new("nav.json")).unwrap();
        let records = EngineApp::load_timings();
        let found: Vec<_> = records.iter().filter(|r| r.path == path).collect();
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].kind, found[0].succeeded), ("navigation", true));
        assert!(found[0].read_ns > 0 && found[0].decode_ns > 0);
    }
}
