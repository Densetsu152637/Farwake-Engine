# Changelog 0.12

### 0.12.0-experimental.1

#### Added

- Choose from ten camera weather presets with timed transitions, wind, shelter, adjustable render budgets, optional lightning and generated delayed thunder.
- GPU acoustic backends can opt into reusing completed trace, probe and readback buffers with `GpuBackend::with_buffer_reuse()`.
- Package static textures and mesh LODs with verified, independently readable mip and buffer ranges while retaining the original assets.
- Import embedded and external JPEG textures in glTF scenes and set a custom macOS bundle identifier in the Release workflow.
- Select skinned mesh detail independently per region while retaining one actor, collision body and skeleton.
- Project optional refracted light onto overhead pool floors with full or half resolution and a patterned fallback.
- DLSS Frame Generation supports independent runtime setup, HDR presentation and optional native UI recomposition, real-frame output and dynamic input sizes.
- Linux zip, tar.gz and AppImage exports can opt into bundling the versioned DLSS Frame Generation plugin with `ENGINE_PACKAGE_DLSSG`.
- Desktop DLSS cameras can opt into Ray Reconstruction for noisy hardware ray tracing. Upscaler status reports the active backend or fallback reason.
- Added native Vulkan DLSS Ray Reconstruction with packed roughness, camera transforms and per-frame history control in `engine-dlss`.
- Render an optional Farwake title movie with a custom game backdrop and preserve 120 fps playback for silent clips with matching nominal and average rates.
- Share a weighted grid flow field across agents and query the next step and cost to the cheapest reachable destination.
- Request visible particle depth, thickness and world normals per camera through the physics fluid renderer.
- Reuse skinned mesh topology, expose previous poses and optionally run desktop skin deformation on a compute-capable GPU with CPU fallback.
- Create and reopen named behavior trees in the portable editor and jump from a diagnostic to its node.
- Enable incremental per-view mesh uploads and Hi-Z buffer reuse, inspect upload counters and compare grouped draws with individual draws.
- Desktop mesh entities can opt into translation interpolation and share their tick positions and redraw fraction with custom pipeline features.
- Cap fog grid density and local lights per view, with optional GPU timing for coloured light shafts.
- Static lights can bake direct diffuse light and shadows with "bake": "all". Clearing the maps restores live lighting.
- Enable `BakeSettings::seams` to reduce visible lightmap seams across smooth UV2 chart boundaries.
- Opaque mesh draws can opt into per-view motion vectors from previous deformed positions, including custom vertex displacement. Native frame literals now require a `mesh_motion` map.
- Collect full CPU workload comparisons and separate software Vulkan correctness logs on hosted Linux runners.
- Document the v0.12.0 optimisation workloads, feature dependencies and benchmark acceptance checks.
- Games can choose a connected controller, switch audio outputs and recover playback on the default device after removal.
- Desktop games can use `ActionFrame.pointer_3d` for the pointer position and fitted viewport size in physical pixels when picking in 3D.
- Desktop games can change VSync while a window is open through the `PresentModeSetting` resource or `WindowSurface::set_present_mode`. The `ENGINE_PRESENT_MODE` override still takes precedence.
- Opt into cached early reflection discovery and bounded strongest-path selection with `AcousticsService::with_reflection_cache`.
- Desktop ray tracing can provide diffuse and specular albedo, world normals, roughness and raw lighting to a reconstruction observer before denoising.
- Delete a local save slot and its backup with `PersistenceStore::delete_slot`. Interrupted deletions finish on the next slot access.
- Opt into per-light shadow caster culling and reuse unchanged shadow atlases with per-tile draw counts and optional GPU timing.
- Compare Lavapipe and VROOOM in optional Linux CI with offscreen images, timing, memory and GPU feature checks.
- Added a hosted comparison of scene extraction, build time and CLI size. The workspace retains Cargo's release defaults to avoid slower 2D sprite extraction with a single codegen unit.
- Enable direct diffuse subsurface scattering on built-in 3D materials with two sample budgets, RGB diffusion distances and optional mapped thickness for backlighting.
- Opt into updating retained mesh transforms and world bounds in place with `Runtime::set_rigid_extraction(true)`.
- Update independent agents in bounded chunks on the engine compute pool and retain serial order for conflicting work.
- Desktop screen readers can select part of a text input. Translation checks now report missing and extra Fluent variables by locale and key.
- Stream desktop 3D material detail within explicit GPU texture and upload budgets while retaining a coarse mip for distant draws.
- Profile named systems and callbacks by stage and compare seeded workload costs with the shared replay runner.
- Batch particle compute passes within each tick and limit cosmetic draws by projected coverage while preserving unlisted gameplay cues.
- Allow selected soft alpha particles to render at half resolution with depth-aware composition. Unlisted gameplay cues retain full resolution.
- Hosts can opt into byte-limited RAM and disk caches for decoded distant scene meshes across restarts.
- World partitions can select optional distant mesh levels across camera views and keep the displayed proxy while its replacement loads.
- Added opt-in indexed world streaming with up to four shared scene readers. Background loads now reuse readers and discard cancelled results.
- `alpha` Render authored alpha cutouts and glTF MASK materials consistently in colour, depth, shadow, motion and visibility passes. Explicit Rust `MeshMaterial` and `MaterialParams` literals now need `alpha_cutoff`.
- `camera` Preview progressive path tracing on perspective desktop cameras and screenshots with bounded quality presets, sample counts and raster fallback reasons. [Primary rays ignore the camera clip planes](docs/rendering-scene-paths.md).
- `geometry` Choose `SubsurfaceQuality::Geometry` to measure thickness in closed meshes and limit diffusion near folds. The [bake limits](docs/rendering-subsurface.md) apply before retained meshes are culled.
- `glass` Transmit the opaque scene through lit glass with adjustable refraction and absorption, or use lower-cost alpha blending. Explicit Rust material literals can use `glass: None`.
- `layers` Add dielectric clear coat and tinted fabric sheen to built-in lit meshes. Explicit Rust material literals can use `layers: None`.
- `maps` Author and import mesh emission and indirect occlusion maps. Explicit Rust mesh and material literals need the new fields documented in the [3D rendering guide](docs/rendering3d.md).
- `sunrise` Export a separate `ocean-path` sunrise with Fresnel reflections and two scattering events in the clouds.
- `transport` Trace textured surfaces, alpha cutouts, analytic lights, shadows, glossy metals and glass transmission with the optional progressive scene tracer.

#### Changed

- Ease the Farwake sunrise, diffuse light through all three cloud banks and hold the title alone on black. Add optional sky reuse for faster ocean rendering.
- Desktop DLSS Frame Generation now queues interpolation asynchronously, skips missed presentation slots and supports an optional output FPS cap.
- World streaming shares persistent Bevy I/O workers with bounded task and byte admission, including before CPU affinity setup.
- Expand the optimisation roadmap with on-demand asset residency, forced loads and checks for CPU progress during file operations.
- Update the engine roadmap with rendering test results, release profile measurements and outstanding hardware requirements.
- Keep fresh fast checks on main and reuse expensive train CI only when the merged source tree matches a successful full run.
- Desktop 3D scenes reveal more on wider displays through 4:1. Picking follows the full output while the HUD keeps its centred pixel fit. Custom hosts can select `SceneFraming::Fixed` to retain the previous framing.
- `ocean-volume` Use per-frame cloud volumes to remove fixed grain from the `ocean-path` film. On a Windows RTX 5080 with Vulkan, [measured 4K rendering time](loading-screen/README.md) fell from 249 ms to 11.4–12.0 ms per frame. The repeating noise lattice changes the cloud shapes.
- `release-trains` Run full checks on the release pull request into `main`. Node pull requests into `release/**` skip hosted checks. [Coverage reuse](docs/testing.md#release-trains) requires a matching tested tree.
- `shader-validation-cache` Reuse material shader validation across unchanged 2D and 3D frames. Edits trigger validation again. Invalid custom shaders still report the same error on each affected frame.

#### Fixed

- `dx12-kernel-compile-failure` Isolate pipeline compilation failures. Ray tracing and path tracing report fallback reasons. A rejected denoiser leaves the effect noisy. A rejected DLSS composite still fails each frame that needs it.
- `dx12-shader-compile-failure` Report DirectX 12 shader rejection at the pipeline build that failed in the wgpu backend, render features, GPU skinning and GPU acoustics. Later valid builds can proceed.
- `native-target-path-limit` Explain Windows path length failures behind linker error `LNK1181` and point to `ENGINE_NATIVE_TARGET_DIR`.
- `vulkan-lit-device-loss` Use one lighting loop to avoid the native Vulkan device loss observed in lit 3D scenes on an RTX 5080 with driver 621.47.

#### Security

- `zbus-advisory-exception` The Linux accessibility bridge uses `zbus` 5.19.0, which is affected by `RUSTSEC-2026-0724`. A peer on a bus that forwards unknown headers can disrupt D-Bus communication. The [temporary exception](deny.toml) in the dependency check does not patch the library. Remove it when `accesskit_unix` uses `zbus` 6.9.0 or later.

#### Docs

- `feature-gaps` Group the [remaining engine work](docs/plans/feature-gaps/plan.md) by dependency and describe its acceptance checks.
- `performance-audit` Separate [measured results](docs/optimisation/audit.md) from untested performance hypotheses and track remaining work.
