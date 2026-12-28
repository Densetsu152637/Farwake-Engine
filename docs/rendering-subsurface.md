# Subsurface scattering on built-in mesh materials

To spread direct light under a dielectric surface, add `subsurface` to
`MeshMaterial`. Start with distances close to the depth light travels in the
material. A longer red distance softens the red edge of a shadow more than
its green or blue edge. For example, this profile uses centimetre-scale wax.

```json
{
  "subsurface": {
    "distance": [0.01, 0.004, 0.002],
    "strength": 0.7,
    "quality": "high",
    "tint": [1.0, 0.9, 0.8],
    "thickness": 0.001
  }
}
```

Omit the profile or set it to null for ordinary lighting. All numbers must be
finite and in 0..1. Within a profile these defaults apply.

| Field | Default | Effect |
| --- | --- | --- |
| `distance` | [0.003, 0.001, 0.0005] | RGB Gaussian widths in metres. Zero keeps a channel local. |
| `strength` | 0.5 | Fraction of diffuse irradiance redistributed. Zero disables scattering. |
| `tint` | [1, 1, 1] | RGB fraction of scattered light retained. |
| `quality` | "low" | Choose "low" for four neighboring samples, "high" for twelve or "geometry" for four constrained samples. |
| `thickness` | null | Optional slab thickness in metres. Null disables transmission in the planar tiers. Geometry requires null and measures the slab. |
| `thickness_from_red` | false | Multiply thickness by linear red from `metallic_roughness_texture`. Requires both the texture and a numeric thickness. |

For thin leaves, set the thickness to the maximum leaf thickness, enable
`thickness_from_red`, and pack thinner areas darker. This uses the existing
texture sample. Green and blue still control roughness and metalness.
Backlighting takes a fraction exp(−thickness / distance) of each scattered
channel, leaving the remaining fraction for reflected diffuse light. Shadow
casters, including the leaf itself, can block the backlight.

## Planar cost and limits

Low and high run in the existing mesh shader on the baseline mesh device.
There are no extra passes, full-screen targets or texture bindings.
The mesh material binding grows by 48 bytes per unique material before
dynamic uniform alignment. Use low on limited GPUs or omit the profile.
For each active fragment and each light in its cluster, low adds four
irradiance evaluations and high adds twelve. Transmission can add one more.
Each lit sample can invoke the existing shadow filter. Limit the screen
area of scattering meshes and the number of overlapping shadowed lights.

The shader samples direct light on the tangent plane at the shaded point,
using the local surface normal, material and light list. It normalizes the
Gaussian weights per channel. Low uses a cross at one maximum RGB distance.
High adds diagonal and double-distance taps. Both can miss narrow light
features or undersample a channel much shorter than the longest one.
The plane extends past the mesh boundary and cannot follow folds or resolve
the actual back surface. Shadow maps and clouds vary across the footprint.
Screen contact and traced masks stay at the receiver. No neighboring object's
color enters the filter. GGX, indirect light, sprites, custom shaders, unlit
surfaces and fully metallic pixels keep their ordinary shading.

Existing serialized scenes need no migration. Rust callers spelling out
every field of `MeshMaterial` or `MaterialParams` should add
`subsurface: None` or use `..Default::default()`. Custom WGSL that constructs
a mesh `EngineMaterial` by position must include the three appended vec4s.

## Measuring closed meshes

Set `MeshMaterial.subsurface` on a built-in lit mesh. This example measures thickness from a closed wax model and gives red light a longer reach than blue.

```json
{
  "subsurface": {
    "quality": "geometry",
    "distance": [0.012, 0.006, 0.003],
    "strength": 0.8,
    "tint": [1.0, 0.92, 0.82]
  }
}
```

## Choose a budget

| Quality | Off-centre direct light evaluations per light | Thickness | Extra geometry |
| --- | ---: | --- | --- |
| `low` (profile default) | 4 | Optional authored slab | None |
| `high` | 12 | Optional authored slab | None |
| `geometry` | 4 | Measured per source triangle | Six triangles per input triangle |

At 1920 × 1080 each tier adds zero passes, zero material texture samples and zero transient full-frame GPU bytes. These are resource counts. They exclude the cost of direct lighting, shadow atlas and cloud visibility evaluations at the offsets, and up to one additional backlight evaluation per light when transmission is active. Contact and traced visibility reuse the receiver mask. Indirect light, emission and specular lobes stay local. There is no screen blur or material lookup from another draw.

## Geometry constraints and cost

Use indexed, non-self-intersecting, consistently wound closed shells. Exact position matches join UV and normal seams. Separate closed components can share a mesh. Each component supplies only its own ray exits. Open edges, inconsistent winding, degenerate faces, missing exits and occupied secondary UVs fail extraction. The bake does not detect every self-intersection. Use the planar tiers for these assets, LOD chains, cutouts, lightmaps, custom geometry overrides or vertex motion. Geometry requires the built-in lit shader and rejects authored thickness and red-channel scaling.

The runtime bakes a separate mesh at first extraction and shares that copy across instances. The source retains its original attributes. The CPU search is quadratic in triangle count, so allow for a first-use hitch.

Each source can have up to 2,048 faces and 6,144 vertices. Each extraction can use up to 8,192 source faces across at most 128 distinct baked meshes. Retained extraction counts a source once, including reused bakes, **before frustum culling**. A 129th distinct mesh can therefore exceed the limit even when it lies outside the view. Moving the camera away does not free that budget. The runtime drops a cached bake when an extraction no longer uses its source and rebuilds it if the source returns. Exceeding a limit reports an error. Choose `low` to avoid baking.

Each face emits seven vertices and eighteen 32-bit indices. GPU buffer payload is 464 bytes per source triangle (seven 48-byte vertices, seven 8-byte distance pairs and 72 index bytes), before allocator overhead. The expanded mesh also increases vertex work in shadow and depth passes. This storage is persistent and independent of resolution. No hardware timing is implied.

A ray from each face centroid follows its inward normal to the nearest exit. Backlighting uses exponential attenuation through this slab. A nonuniform transform rescales the gap as a pair of parallel planes. Thickness can step across faces on curved or tapered objects. Shadows, including self-shadowing, can suppress backlighting. The renderer does not trace a light path through the solid.

Diffusion samples the direct light field within the face plane. A conservative distance to the crease boundaries of coplanar faces limits the radius. The footprint shrinks at folds and can collapse on concave patches or fine curved tessellation. The smallest transform scale bounds reach under stretching, with a conservative bound under shear.

## Rust and shader integration

Handle `SubsurfaceQuality::Geometry` in exhaustive matches in the project and pipeline crates. Project extraction calls `rendering3d::bake_subsurface_geometry` automatically. Direct pipeline users must supply the returned mesh and its second stream via `GpuMesh::from_engine_vertices_with_uv2`. The two floats are local thickness and clearance. Never use ordinary UV coordinates here. Only the geometry program consumes these distances. Existing custom WGSL bindings stay unchanged.
