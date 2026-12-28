# Progressive scene paths

**Experimental camera.** The desktop window and screenshot use the same
primary rays. They start at the eye and travel up to 1,000,000 world units.
The perspective camera's near and far planes do not clip these rays yet.
For example, with planes at 1 and 10, a surface straight ahead at depth
0.5 or 12 can appear in the traced image. A successful sample count does
not indicate that clipping was applied. Omit `path_tracing` to use the
raster camera when the scene relies on its clip planes.

## Author a desktop camera

Set `Camera3D.path_tracing` on the startup camera. Omit it for ordinary raster
rendering. The camera that opens the device determines whether it requests
Vulkan ray query. Check `GpuRenderer::pipeline_status().path_tracing` or the
screenshot report's `screenshot.path_tracing`. A non-null `fallback_reason`
means raster rendering took over. Disabled cameras omit this field.

The [Light Gates scene](../examples/scene-paths/scene.json) uses this setting.

```json
{"path_tracing": {"quality": "balanced", "samples": 4, "max_bounces": 3}}
```

The desktop advances one sample per frame until the target. A screenshot
finishes the stationary frame before PNG encoding. Run the example from the
repository root on a device with Vulkan ray query. The first command opens a
window and the second writes a PNG, 960x540 unless a size is given. The second
fails with the reason when the renderer falls back to raster.

```text
cargo run -p engine-desktop --example scene_paths -- --window
cargo run -p engine-desktop --example scene_paths -- gates.png 960x540
```

The example project has no gameplay crate, so `engine run` rejects it with
`project.rust.missing`. For a project that has one, the [engine command](commands.md)
takes `--render-backend vulkan`, `--screenshot` and `--screenshot-size`.

A scene falls back to raster, with a reason, when a mesh samples an external
texture stream, the scene has an enabled `ParticleEmitter`, a mesh has vertex
colours, or the shading tables exceed their limits. These checks run before any
ray tracing resources are built.

| Setting | Default | Range or meaning |
| --- | --- | --- |
| `quality` | `balanced` | `preview` quarter, `balanced` half or `native` full viewport dimensions, rounded up |
| `samples` | 8 | 1 to 64 samples per pixel |
| `max_bounces` | 3 | 0 to 8 secondary rays per path |

The desktop caps each sample at 4,194,304 rays before secondary and visibility
rays. It holds one history for the main view. Camera, transforms, asset identity,
material, lighting, origin and size changes restart accumulation. Desktop scene
transitions use the existing history reset. Custom hosts should call
`reset_temporal_history` for cuts. XR eyes continue to use their own renderer.

Perspective cameras trace all extracted meshes, including off-camera surfaces.
Extraction happens before the renderer checks device support. Requesting paths
therefore disables camera frustum culling even on raster fallback. Remove the
setting on unsupported targets to restore normal extraction cost.
The ambient setting supplies a uniform sky. Exposure scales the directional,
point and spot lights. Each light casts visibility rays. The tracer supports
scalar emission, metallic and roughness factors, textured cutouts and refractive
glass. It applies slab absorption as a single thickness-based tint at each
transmission. The linear image replaces the scene input before post-processing,
tone mapping, HDR presentation and UI. Raster mesh draws and separate hybrid
lighting effects do not contribute a second time.

Missing hardware, empty scenes, unsupported materials or over-budget inputs
select raster rendering. Unsupported inputs include auxiliary texture maps,
nonwhite vertex colours, unlit, custom, layered or subsurface materials, ordinary
alpha blending, shadow exemptions, baked lighting, area lights, authored LOD,
displaced meshes, atmospheric or depth effects, decals, render overrides,
temporal upscalers, frame generation, GPU terrain, water, foliage, physics
render features and live GPU particles. Only extracted mesh draws contribute
geometry. Hosts with custom pre-upscale geometry features must use raster
rendering because those features cannot supply intersections.

## Small-scene validation

On a Windows RTX 5080 with Vulkan, the debug `camera_paths` test used a 96 by 64
target, a 96 by 54 fitted viewport and 48 by 27 traced pixels. The first desktop
frame and readback took 5.514 seconds including initialization. Three further
samples with readback took 4.574 ms. Across the two tests, sampled device-wide
memory rose from 2,767 to 3,064 MiB and sampled utilization peaked at 11%.
These are short test observations. They cannot predict full-resolution frame time.
The two running-mean textures use 32 bytes per traced pixel and the resolved HDR
texture uses 8 bytes per viewport pixel, in addition to acceleration structures,
shading tables and ordinary presentation targets.

## Low-level transport

Renderer integrators can create `engine_render_rt::transport::ScenePathTracer` after the
ray-query self-test succeeds and the effect is enabled. Leave it absent when disabled.
The reference `PathTracer` retains its Lambertian sky and emission model.

Pass the device, width, height, materials and lights to `ScenePathTracer::new`.
Set each `RtInstanceDesc::material_index` to its zero-based `PathMaterial` record.
Indices beyond the table use the last material. Supply `PathTexture` with tightly
packed sRGB RGBA8 pixels and one UV per local mesh vertex. The shader interpolates
UVs and repeats the map using nearest sampling. Triangles missing a UV use the
base multiplier alone. Combined alpha below the cutoff rejects the candidate
on camera, secondary and visibility rays. Reusing slices shares uploaded data.

After committing the scene, call `record_frame` with the command encoder, scene
and `PathTracerParams`. Read the current `output_view` after each call because it
alternates between two textures. RGB stores the linear running mean and alpha
stores the sample count. Reset on camera, geometry or parameter changes.
`set_shading` replaces the tables and resets accumulation on success.

Depth zero includes visible emission, sky and direct lighting. Each non-glass
hit samples one uniformly selected analytic light with a visibility ray.
Light directions point along emitted rays. Local lights fade to zero at range.
Secondary rays sample Lambert diffuse, GGX metal or smooth glass. Glass uses
the winding normal and assumes an air boundary. Glass blocks direct shadow
rays. Nested media and refracted shadow caustics are outside this model.

The tracer accepts up to 16 continuations, 32 lights, 65,536 materials and
16,777,216 samples per pixel. The two accumulation targets together occupy
32 bytes per pixel, capped at 512 MiB. The shading table including UVs and
textures is limited to 128 MiB or the device storage limit, whichever is smaller.
The ignored Vulkan tests in `crates/engine-render-rt/tests/scene_paths.rs`
exercise single-pixel readbacks. All three passed on a Windows RTX 5080 with
Vulkan and zero non-finite samples. These checks do not measure full-scene speed.
