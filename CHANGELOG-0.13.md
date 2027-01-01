# Changelog 0.13

### 0.13.1-experimental

#### Added

- `ais-movement` Route agents through a shared navigation service with acceleration, braking, turn limits, obstacle costs and optional avoidance. Use absolute navigation and crowd goals. Crowd arrival positions remain local. Blocked routes stop controllers. New routes take priority over replans, then the longest-waiting replan goes first.
- `ais-navmesh-bake` Bake static scene geometry with `navigation_bake`, modifier volumes and generated jump and drop links. Bakes exclude children of moving entities and count link generation against the work budget.
- `ais-navmesh-queries` Use area costs, filters, spatial queries and partial paths. Check the `partial` flag in `navigation_query` even when status is `reached`. A query for a missing or unreadable navmesh can fail without breaking later ticks.
- `ani-constraints` Aim, twist or override bones in animation graphs. Constrain position, rotation or parenting and solve joint chains with FABRIK or CCD.
- `ani-foot-ik` Guide hands, feet, elbows, knees and gaze with `humanoid_ik`. Optional grounding adjusts the pelvis and aligns feet on the first update. A foot with no ground hit keeps its animated pose. Timed updates can lock a planted foot. An explicit foot target releases it.
- `ani-graph-core` Combine triggers, conditions, exit times and clip completion in transitions from any state. Choose restarts, blend curves or inertialization and listen for state events. Override clips per player, register native `custom_pose` nodes and crossfade `engine.AnimationPlayer` clips while preserving the rest pose.
- `ani-spring-bones` Add follow-through with `trail` and `spring_chain`. Tune stiffness, damping, gravity and angle limits. Spring joints check for clear positions among overlapping sphere and capsule colliders.
- `ast-perf-markers` Record nested markers, counters and asset load timings. Export ticks with `ENGINE_PROFILE_CSV` or Chrome traces with `ENGINE_PROFILE_TRACE` and `trace-export`. Use separate files for each report. Native hosts can use `load_resident_timed` for audio, `GpuFrame` tokens for asynchronous GPU timing and `HostOutput` to reserve a report file.
- **Browser Play #249** Pass a trusted Rust game’s manifest to `engine browser-play` and open the private URL on the same computer. A local companion runs Rust and renders the game. One browser tab controls Play, Stop, Reload and keyboard or pointer input. Audio stays silent. Reload reads saved scene changes. Relaunch after Rust or dependency changes.
- `fnd-editor-controller-modules` Editor commands now have separate modules. Query optional `PlayHost` capabilities with `EditorController::host_capability`. An `EditorFeature` can veto Play and Reload Game.
- `fnd-play-channel` Exchange requests, replies and events through the native editor’s bounded Play channel. Subscriptions and request numbering survive reloads. Drain queued messages after Stop. The editor reports output loss and preserves valid text around invalid UTF-8 on Windows.
- `fnd-script-builtins` Declare built-ins with `BuiltinDecl` and call `register_builtin_fn` before startup. Authorize gated calls through `capabilities.grants`. Include `grants` in explicit Rust `Capabilities` and `ScriptCapabilities` literals. Script writes to script components may change only `seed`. After a script change, outgoing `on_stop` handlers retain only permissions shared by both configurations.
- `net-lobby-connect` Join relayed sessions by code, use quick join and share member attributes. Chat and LAN discovery are opt-in. Codes expire after 24 hours by default. Specify `region` with multiple relays. Region probes help matchmaking minimize the worst latency among players.
- `net-online-identity` Upgrade servers before deploying protocol v2 clients. Updated servers still accept v1 token-only clients. Enable persistent guest or provider accounts, deletion, bans and restrictions. Store identities and sanctions in separate files with names that differ by more than case.
- `prf-block-textures` Repackage projects to generate version 2 graphics packs. Supported devices use BC7 for eligible four-channel maps and BC5 for built-in lit normals. Streaming and unsupported devices keep RGBA8. Custom loaders must retain the optional `TextureAttachment` through upload. Reserve `project.json` for the staged launch manifest.
- `prf-frame-gate` Compare shader compositions, allocations, draws and instances against recorded counts for three reference scenes. Incomplete frames fail the comparison. Fullscreen counts include two presentation copies. On supported hardware, `prf_frame_gate` reports CPU time and a GPU timing upper bound at 3840 × 2160.
- `vfx-water-interaction` Enable ripples and wakes around floating bodies. Shape waves with deformers or textures and add surface and deep foam. Water queries and buoyancy sample the resulting height.
- `vfx-water-surface` Screen-space reflections, sunlight scattering, camera-centred ocean detail and dry volumes are opt-in. In existing scenes, GPU water can now reveal submerged glass, transparent meshes and particles. Water absorption stops at the surface when looking up into air. The default 320 MiB budget per view covers textures and buffers. CPU fallback reports unsupported effects.

#### Changed

- `fnd-components-split` Built-in components now have separate modules and a shared registration list. The module split preserves public import paths and serialized documents.
- `fnd-scene-extract` 3D scene extraction now separates camera, mesh, light, post-processing and particle handling.
- `fnd-scene3d-split` The desktop 3D renderer now separates camera, lighting, material, mesh and upload code.
- `prf-cloud-quality` Compare cloud pass times and image differences at full, half and quarter resolution with `prf_cloud_quality`. The default remains full resolution.
- `prf-dx12-startup` Pipeline features can prepare concurrently. Each `PipelineFeature::prepare` must work independently. OpenGL prepares pipelines on one thread. Diagnostics identify the feature whose shader failed. Unpackaged DirectX 12 builds accept an absolute `dxcompiler.dll` path in `ENGINE_DXC_PATH`. Measure the first lit frame with `prf_dx12_startup`.
- `prf-extraction-copies` Extraction skips 2D material lookups for 3D-only meshes and shares unchanged draw data. Use `DrawId` and `Shared<MeshMaterial>` for mesh draws. Convert keys in `mesh_options` and `mesh_motion` to `DrawId`, wrap options in `Shared<MeshDrawOptions3D>` and keep `MotionSnapshot` values unchanged. Collect each map before wrapping it in `Shared`.
- `prf-motion-120` Desktop redraws interpolate 3D cameras and meshes between ticks and reuse unchanged scenes. Teleports, newly visible meshes and changes in shear use the current pose. Camera cuts reset history across pause and resume.
- `prf-probe-batches` Built-in materials store reflection probe blend weights per instance so compatible meshes can share a batch. Lit sprite shaders compose again.
- `prf-shadow-batches` Compatible shadow casters stay instanced when another caster changes mesh. Set `MeshLods.shadow_bias` from 0 to 7 to allow coarser shadow meshes up to the camera’s selected level. Zero keeps the finest level. Include `shadow_bias` in explicit `MeshDrawOptions3D` literals.

#### Fixed

- `REL-experimental-version` Experimental releases now increment the numeric patch or minor version. Packaging checks the tag against the engine workspace version.
