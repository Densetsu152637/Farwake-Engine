# Navigation meshes

`engine-navigation::bake(&BakeInput)` builds an immutable polygon mesh from
explicit world-space triangle floors and solid axis-aligned box obstacles.
It supports disconnected islands, ramps, steps and up to eight overlapping
vertical floor layers per XZ cell. Existing `Grid`, `Graph` and waypoint
followers remain available.

Run the obstacle-detour example with
`cargo run -p engine-navigation --example navmesh`.

## Bake contract

Coordinates are Y-up. By default, triangle floors accept either winding.
With `downward_faces_block_only: true`, the bake uses triangles with a downward
normal to limit headroom and only considers upward faces for floors.
This mode uses the vertex height directly on flat surfaces. Authored documents
that omit the setting retain the original plane calculation. At exactly the
agent's height, rounding in that calculation can still close a passage.

The bake clips triangles against a bounded XZ raster, groups coplanar fragments
into layers, rejects positive-area duplicate/overlapping floor triangles by default,
and retains only completely covered cells. Coverage uses double-precision
clipping and polygon subtraction. Any unresolved positive-area remainder
blocks the cell.

Authored documents using only the original bake options repeat each cut at a
shared triangle edge. Rounding can leave a thin gap there. Repeating the cut
preserves the cells and routes of existing bakes, including those gaps.
Scene bakes and documents that enable `solid_walls` or `downward_faces_block_only`,
provide `links`, or supply nonempty `areas`, `area_volumes` or `exclude_volumes`
reuse the original edge to avoid that repeat cut. Enabling one of these
options can restore cells along a shared edge and change a route.

Each retained cell becomes a convex quad on its source plane.
Quads connect only through shared cell edges whose endpoint height differences
fit `max_step`. Disconnected floors never acquire arbitrary waypoint links.

`BakeSettings` defaults are `cell_size: 0.25`, `agent_radius: 0.25`,
`agent_height: 1.8`, `max_slope_degrees: 45`, `max_step: 0.3`.
Steep surfaces cannot supply walkable floors. Upper triangle fragments and box
obstacles remove floors without headroom. Each candidate retains its lowest
overhead elevation, including partial ceilings. Radius clearance checks the
entire candidate cell's maximum agent-top elevation against neighboring overhead
spans; step portals also check the highest transition elevation against both
endpoint spans. Radius clearance uses conservative square erosion, rounded
**up** to whole cells. This guarantees at least the
requested horizontal radius against missing/blocked cells, but can reject a
passage that would fit an exact circular agent. Choose resolution accordingly.

This is a layered, explicit-surface baker (see Baking from a scene), not voxelization or
Recast equivalence. Supply wall/solid geometry as obstacle boxes or enable
`solid_walls` for steep and vertical triangles. Triangles meeting at
different slopes inside a cell can leave a conservative hole; align surface
changes/steps with the raster or use smaller cells. Coplanarity/overlap tests
use small floating-point tolerances; coverage never deliberately fills an
unresolved hole. Numerical ambiguity can conservatively reject usable cells.
Swimming is not supplied.

Limits are 65,536 vertices, 32,768 triangles, 4,096 obstacles, 65,536 occupied
XZ cells/polygons, eight layers and 128 clipped fragments per cell (262,144
total), and four million bake operations. Coverage subtraction is charged to
that work budget before clipping, with at most 1,024 remainder polygons per
cell and 64 vertices per remainder. Coordinate magnitudes cannot exceed
100,000; all values must be finite. Oversized bounds are rejected before raster loops.
Radius/cell ratio is at most 128. Degenerate triangles, invalid indices,
overlapping floors and invalid settings return errors; zero walkable polygons
is a valid bake result.

## Queries and native callers

`NavMesh::nearest(position, QuerySettings)` returns the closest geometric point
on a polygon within `max_distance`, including on sloped floors. Its polygon
scan budget fails explicitly if insufficient. `find_path(start, goal, query)`
returns `NavPath::Reached { points, polygons }`, `Unreachable`, or
`BudgetExceeded`. Invalid/nonfinite inputs return errors. Endpoints are projected
onto their closest eligible polygons; queries do not promise the original
off-mesh endpoints are traversable. Overlapping-floor ties resolve deterministically.

Queries search polygon adjacency with A*, then string-pull shared portals.
Portal crossings are lifted to each floor plane, preserving ramp/step changes;
only collinear 3D points are removed. Paths remain within the eroded polygons.
They are corridor-smoothed, not guaranteed globally shortest across every
possible corridor. The query defaults are `max_distance: 2`,
`max_polygons: 65536`, `max_expansions: 16384`, `max_points: 4096`.
`max_points` bounds intermediate portal crossings as well as returned points;
use a larger limit for long corridors. Funnel restarts have a four-million
operation ceiling. Queries do not return partial paths on exhaustion.

## Areas, filters and partial paths

`BakeSettings.areas` defines up to 32 area types as `{"id":1,"cost":4,"blocked":false}`:
`cost` (`0.01..=1000`) multiplies the cost of entering a polygon of the area and
`blocked` areas are walked only by queries that include them. `area_volumes` (at most
4,096 boxes, `{"area":1,"min":[..],"max":[..]}`) give the floors they touch an area;
later volumes win and uncovered floors are area 0.
Invalid costs, duplicate ids and undefined ids are `Error::Invalid`;
too many definitions are `Error::LimitExceeded`.

A `NavFilter` (`include`, `exclude`, `costs`; at most 32 entries each) adjusts one query.
`NavMesh::find_route_filtered(start, goal, query, overlay, filter, partial)` returns a
`FilteredRoute`. With `partial`, an unreachable goal yields the route to the reachable
point closest to it and `partial: true`; an exhausted query budget stays
`BudgetExceeded`. An overlay belongs to a single bake and its clones. Passing an
overlay from another bake to a route query returns `Error::Invalid`, even when the
polygon counts match. The A* heuristic uses the same thousandth-unit rounding as
polygon hops.

Spatial queries, each under a filter (dynamic overlay obstacles are not consulted):

| Call | Result |
| --- | --- |
| `project` | closest walkable point within `max_distance` |
| `raycast` | where a straight XZ walk first leaves the surface, with edge normal |
| `random_reachable_point` | seeded connected point within the original XZ radius, or `None` if the disk misses the surface |
| `distance_to_edge` | closest border of the connected surface |
| `polygon_corners`, `polygon_area` | baked quads for debug drawing and sampling |

## Project assets and runtime callbacks

Register a manifest asset with `kind: "navigation"`. Its file is a bounded
16 MiB JSON `NavMeshDocument`:

```json
{
  "version": 1,
  "input": {
    "vertices": [[0,0,0], [4,0,0], [4,0,4], [0,0,4]],
    "triangles": [[0,1,2], [0,2,3]],
    "obstacles": [],
    "settings": {"cell_size":0.25,"agent_radius":0.25,"agent_height":1.8,"max_slope_degrees":45,"max_step":0.3}
  }
}
```

Assets store source geometry/settings rather than trusting serialized topology.
`simulation::load_navmesh` validates and bakes the document, returning
`Arc<NavMesh>`. `navigation_from_meshes(project, asset_ids, settings, obstacles)`
uses registered mesh positions/indices to produce the same validated document.
It accepts at most 128 mesh assets, already positioned in world space; it does
not infer scene-instance transforms. Native code can construct `BakeInput` with
transformed vertices directly.

Author `engine.NavigationAgent` version 1 data as:

```json
{"navmesh":"level-navigation","target":[3,0,3],"speed":2,"repath":0,"query":{"max_distance":1,"max_expansions":16384}}
```

`navmesh` and `target` must appear together, with no nonempty `waypoints`.
Omit both for existing waypoint mode. A changed component or incremented native
`repath` counter queries from the current world pose. Successful projection
snaps the starting pose onto its polygon before following, so an unvalidated
off-mesh connector is never traversed. The goal is the projected endpoint.
Failed routes stop movement and emit `navigation.failed` with `target` and
`reason` (`unreachable` or `budget_exceeded`). Successful queries emit
`navigation.repathed` with `target` and `polygons`; arrival emits
`navigation.arrived` with `position`. Events use existing `EventBindings` and
`register_event_handler`, delivered at the beginning of the next runtime tick.
Invalid assets/configuration fail the simulation boundary rather than becoming
successful routes. Incrementing `repath` retries a failed route.

Navigation meshes, `target`, `waypoints` and link endpoints use **absolute** world
coordinates. The service converts obstacle and link entity transforms to that
frame on every sync. Absolute positions equal
local `Transform` coordinates while `WorldOrigin.offset` is zero, so worlds that never rebase
are unaffected. With [large-world coordinates](world-coordinates.md) the runtime queries the
mesh at `offset + local`, keeps each follower's path in the local frame of the origin that
was current when it was planned and converts to the current frame when it writes the
`Transform`, so a follower walks on unchanged across an origin shift. `navigation.arrived`
also carries `absolute` (f64). The mesh itself is f32, so a navigation mesh far from the
absolute origin (beyond about 100 km) has the f32 resolution of its coordinates.

Runtime limits are 1,024 followers, 16 cached meshes, 262,144 cached polygons,
and one million reserved nearest-scan/search operations per sync. Up to four
query-only meshes can occupy spare cache space. They yield to active components
when either cache limit would be exceeded. Failed queries never reserve a slot.
Environment queries snapshot the overlay and area filter on submission and release
the mesh when the job completes or fails. Meshes are immutable while cached.
Rebake changed geometry and reset/reload the scene to use it. Native transform
writes must respect navigation pose ownership or request a repath. Existing
kinematic-only physics sharing and parent-transform conversion still apply.

Crowd agents also take absolute targets. A target inside the clearance rim can
project to the nearest walkable point. For example, a floor ending at x = 15
with 0.5 m cells and a 0.3 m bake radius ends at x = 14.5 after erosion.
A request for x = 14.75 stays unchanged in `navigation.repathed`, but the
agent steers toward x = 14.5. The crowd's `navigation.arrived.position`
reports its actual local position. Add the current origin to compare it
with the absolute route endpoint.

Crowd steering, runtime obstacle carving, off-mesh links and formations are documented in
[Crowds, carving and off-mesh links](ai-crowds.md).

## Baking from a scene

`simulation::navigation_from_scene(project, settings, obstacles)` (MCP: `navigation_bake`
with `scene: true`) collects the startup scene's static geometry with parent transforms:
the colliders of `fixed` `engine.PhysicsBody3D`s (all shapes, compound parts and
heightfield holes included, sensors ignored) and the meshes of `MeshRenderer`s on entities
without a body. Entities that move or steer are left out, together with their children. It sets `solid_walls`, so steep
and vertical triangles block the floor where they rise more than `max_step` above it, and
overlapping floors are merged. More geometry than the bake input limits (or a convex hull
of more than 64 points) is `navigation.capacity`; no partial document is returned.

Scene bakes set `downward_faces_block_only` and store solid faces wound outwards,
including the undersides of convex compound parts. A slab with 1.5 m of clearance
blocks a 1.8 m agent below it while its top can still be walkable. Re-bake existing
scenes to include those underside triangles. Mesh, trimesh and heightfield floors
accept either source winding. Round colliders are 12-sided approximations.
The floor deep inside a solid taller than `agent_height` can remain as a closed-off island.

`area_volumes` change the area type and `exclude_volumes` remove the floors they touch.
Both require positive XZ overlap with the cell. On a slope, only the floor heights
inside that overlap count toward contact. A box above the low end of a ramp can
leave the cell unchanged even if the ramp reaches the same height farther uphill.

`links` (`{"max_jump_distance":2,"max_drop_height":3,"cost":2}`; absent disables) generates
two-way jump links across gaps and one-way drop links down ledges from the open edges of
the mesh, at most 1,024, about 1 m apart. Every `NavOverlay` routes over them, so
`move_to`, crowd agents and environment queries use them; `find_path` does not.
`NavMesh::generated_links` lists them. Links are not checked for headroom along the jump
arc, and followers cross them in a straight line. `set_link` rejects IDs at or
above `GENERATED_LINK_BASE` to protect the baked links. Heightfield holes must
name valid cells in the grid or the bake fails.

## One navigation service

`engine.NavigationAgent` followers (behaviour and state tree `move_to`, smart object
walking), crowd agents and environment queries share one `NavigationService` per scene:
the baked mesh plus one overlay of carved and cost-raising obstacles and off-mesh links
(`navigation_map(world, mesh_id)`). Obstacle and link changes are applied incrementally,
without rebaking, and routed followers replan from where they are (not while on a link).
A successful replan emits `navigation.repathed` with `reason: "invalidated"`.
A blocked replan emits `navigation.failed` with `reason: "blocked"`. New routes
that exceed the sync budget and searches exceeding an agent's own limits fail
with `reason: "budget_exceeded"`. An invalidated route awaiting shared planning
time stops and retries on a later sync. The longest waiting replans across all
meshes go first after new and edited targets. Mesh revisions only signal changes.
Followers emit `navigation.link_entered` and `navigation.link_exited` only for
endpoints reached before or at the stopping point.

`engine.NavigationObstacle` with `cost` (`1..=1000`) multiplies the path cost of the
floor it covers instead of carving it. Optional `engine.NavigationAgent` fields:

| Field | Meaning |
| --- | --- |
| `filter` | `NavFilter` for this agent's routes and environment queries |
| `acceleration`, `deceleration` | speed change limits (units/s²) with braking to the driver's arrival radius and any required in-place turn |
| `turn_rate` | degrees per second; the agent turns in place until aligned |
| `stopping_distance` | distance cut from the end of the planned route, measured on XZ for controllers |
| `avoidance`, `radius` | ORCA avoidance among avoiding navigation agents of one mesh |

With none of them set, movement is as before. With `avoidance`, ORCA chooses the
direction, so `turn_rate` does not apply; crowd agents and navigation agents do not
avoid each other. An agent with a `CharacterController3D` writes `desired_velocity`
instead of the `Transform`; it walks across links but does not jump, and ignores
`avoidance`. Authored `waypoints` and 2D controllers still cannot share the entity.

## MCP authoring

With write access, `navigation_bake` accepts `meshes` (asset IDs) or `scene: true`, `output`
(new project-relative JSON file in an existing directory), optional `settings`
and `obstacles` (`settings` may hold `areas` and `area_volumes`). It validates/bakes before publishing the file and never
overwrites an existing path. It returns polygon count, content hash and a
manifest asset entry with a placeholder ID. Add that entry to `project.json`
using normal revision/hash-aware `file_write`, choosing a unique asset ID.
The manifest is not silently changed by baking. Source data is copied into the
document; rebake after source edits.

Read-only `navigation_query` accepts `path`, `start`, `goal` and optional `query`
limits, `filter` (a `NavFilter`) and `partial`. Set `partial` to true to request a
route to the closest reachable point if the goal is unreachable. Such a route
still has `status` set to `reached`. The returned `partial` flag indicates whether
the route stops short.

Each jump or drop appears in the `links` array in path order. Use the zero-based
`entry_index` and `exit_index` to identify the consecutive `points` that require
off-mesh traversal. The `link` field is the native link ID. A true `forward`
means traversal from the link's start to its end. Jumps can run in either
direction and drops run downhill only. A route with no crossings, an unreachable
result or a budget limit returns an empty `links` array.

`navigation_query` can read the generated file before manifest registration. Both tools use
the shared project/navigation APIs, reject traversal/protected paths and do not
compile or execute game code. Asset discovery accepts navigation kinds and
reports settings, polygon counts and NavigationAgent uses.

## Algorithm references and decision

The explicit layered raster keeps dependency/build requirements small and
makes conservative clearance and work limits inspectable. A full Recast import
would provide richer arbitrary-scene processing but is outside this bounded
explicit-surface contract. The implementation follows the geometry/portal
separation described in Mikko Mononen's
[funnel explanation](https://digestingduck.blogspot.com/2010/03/simple-stupid-funnel-algorithm.html)
(2010): polygons establish a corridor; portals smooth it after clearance is
accounted for. Recast's
[erosion implementation](https://github.com/recastnavigation/recastnavigation/blob/main/Recast/Source/RecastArea.cpp)
is a primary reference for eroding walkable regions before path queries;
this implementation deliberately uses a simpler conservative square erosion.

Focused validation: `cargo test -p engine-navigation`,
`cargo test -p engine-project --test ai --test physics -- navmesh:: simulation::`, and
`cargo test -p engine-mcp --test navigation`.
