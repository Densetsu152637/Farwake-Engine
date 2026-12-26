# Progressive scene paths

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
