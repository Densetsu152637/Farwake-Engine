# Moving a project from Farwake 0.12 to 0.13

Before upgrading, commit your game’s source and lockfile and back up any online stores. [Pin the engine dependency](using-the-engine.md) to `v0.13.0-experimental.1` when you are ready to test the new version. Keep the previous pin and a compatible server available until you have verified your game. Use copies of your stores for the first run.

## Check a game in Browser Play

Use the [Browser Play walkthrough](browser-play.md) with a trusted project. The companion builds and runs the game’s Rust code with your account’s privileges. It renders with wgpu on the same computer. The browser receives frames and sends input. Treat the launch URL as a secret.

Confirm that the project name, scene and script count match your game. Press **Play** and try a bound action. **Stop** should leave no live scripts. After a scene edit, **Reload** should pick up your changes. End the session and relaunch after changing Rust code or dependencies.

The companion keeps saves separate and leaves the game’s lockfile alone. It patches a matching engine Git dependency to the selected checkout. Check your pinned dependency with a normal native build as well. Browser Play provides a local preview with silent audio. It does not change web exports or the editor’s message channel.

## Upgrade online servers before clients

New clients use [lobby protocol v2](online-services.md). Updated servers also accept token-only v1 clients. Each connection keeps its initial version, so reconnect to change versions. The signed token format stays the same.

- Enable guest or provider sign-in, chat and LAN discovery explicitly. Use a unique name for each provider. Creating a guest device secret requires hard-link support in the destination directory.
- Choose separate files for identities and sanctions. If either file is new and both use the same directory, their names must differ by more than letter case, even on a case-sensitive volume. Each snapshot has a 64 MiB limit.
- Custom player directories that support deletion must return true from `PlayerDirectory::supports_deletion` and remove the data synchronously in `forget`.
- Set the session’s `region` when configuring multiple relays. Codes expire after 24 hours by default. If joining returns `ConnectError::CleanupRequired`, poll the client and retry `CancelJoin` with the original request ID or disconnect before trying again.
- After a successful relayed join, consume `RelayedSession::initial_game_events` before polling the game link. Read pending online notifications from `RelayedSession::notifications`.

## Update Rust struct literals

Rust requires a value for each new field, even when the corresponding JSON field has a default. Keep the values from your game and put `..Default::default()` last in explicit literals for `AnimationPlayer`, `AnimationGraphPlayer`, `NavigationAgent`, `NavigationObstacle`, the navigation mesh `BakeSettings`, `WaterBodyComponent` and `OnlineLimits`. For a token-only server, add `identity: None` to `ServerFileConfig`.

## Update Rust frame construction

Import `DrawId` and `Shared` from `engine::project::rendering3d`. Set `MeshLods.shadow_bias` and `MeshDrawOptions3D.shadow_bias` in explicit literals. Zero preserves the finest shadow mesh. Values up to seven allow coarser geometry within the camera’s selected detail level.

| Field | Migration from 0.12 |
| --- | --- |
| `MeshDraw3D.id` | Convert the former string into a `DrawId`. |
| `MeshDraw3D.material` | Wrap the material in `Shared<MeshMaterial>`. |
| `SceneRenderFrame.mesh_options` | Convert each string key to `DrawId` and wrap each value in `Shared<MeshDrawOptions3D>`. Collect the pairs into a `BTreeMap` and wrap the map in `Shared`. |
| `SceneRenderFrame.mesh_motion` | Convert each string key to `DrawId` and keep each `MotionSnapshot` unchanged. Collect the pairs into a `BTreeMap` and wrap the map in `Shared`. |

Use `Default::default()` for empty maps. An outer `.into()` wraps an already converted map and leaves its key and value types intact. Use `.iter()` for borrowed iteration. The first mutable access to a shared map copies it, preserving the other frames.

The desktop runner blends 3D camera and mesh poses between simulation ticks. If your game draws a custom effect attached to a moving entity, [match the desktop interpolation](optimisation/interpolation.md) to keep the two in step.

## Rebuild graphics packs and check render limits

- Package again to generate [version 2 graphics packs](optimisation/asset-pack.md). For a custom source manifest, keep `project.json` available as the launch manifest. If it would replace referenced content or the staged project fails validation, packaging returns `package.manifest.conflict`.
- Native loaders should keep the optional `TextureAttachment` returned by `graphics::load_for_render` or `graphics::attach` alive for as long as uploads need it. A failed refresh leaves decoded pixels available. A supported device can use BC5 for built-in lit normals. Other BC5 bindings, streaming and devices without BC support use RGBA8.
- Make each `PipelineFeature::prepare` independent of preparation order. For an unpackaged DirectX 12 build, `ENGINE_DXC_PATH` accepts an absolute path to `dxcompiler.dll`. A shipped compiler beside the executable takes precedence. Packaged games ignore the override. DirectX 12 can fall back to FXC, which supports up to Shader Model 5.1. Check `context.dx12_shader_compiler` in the frame timing report for the fallback reason. The development override alone cannot enable hardware ray queries.
- [Check existing scenes at the waterline](world-water.md#refraction-at-the-waterline) before retuning materials. Even with the new effects off, GPU water can now reveal submerged glass, transparent meshes and particles. For an underwater camera, the renderer no longer counts air above the surface toward water absorption.
- The GPU pass for transparency through water has a default budget of 320 MiB per view for textures and buffers combined. Dry volumes can add a private buffer. Device storage binding and buffer size limits still apply. An over-budget request fails the render. Lower render resolution or adjust `WaterRefractionBudget`. `FrameTargets::refraction_bytes()` reports the combined size of retained textures and buffers.
- With interaction and breaking foam, river crest sampling is limited to 4,194,304 estimated segment checks per river per tick. At zero `foam_threshold`, Gerstner waves skip crest sampling. Choppy FFT waves can still fold, so the limit still applies. If `water.interaction.river_foam_budget` appears, reduce grid resolution or river subdivisions to restore the skipped river.
- `InteractionField::frame` returns an immutable `Arc<InteractionFrame>` of the completed samples. A disturbance appears after the next step. River immersion follows waves and interaction height. Flow and immersion end at the ribbon boundary. CPU fallback reports unsupported effects.

## Update scripts and editor hosts

Add `grants` to explicit Rust `Capabilities` and `ScriptCapabilities` literals. The [authored read, write and grant lists](scripting.md) default to empty. Each list accepts up to 16 names of at most 128 bytes each.

- Register declared built-ins before startup. Only read-only built-ins may be ungated. Reserve `engine.after` for the script timer.
- On `engine.ScriptGraph` and `engine.TextScript`, `engine.component_set` can change only `seed`. Use trusted authoring or native code for permissions, programs and execution policy. Outgoing `on_stop` handlers retain only the permissions shared by the old and replacement configurations.
- A trap discards staged script writes and events. Direct changes made by trusted native callbacks survive later traps.
- Register [native editor](editor.md) event subscriptions explicitly with `listen_play_messages`. A request alone creates no subscription. After Stop, drain messages before starting another game or changing documents. A custom host retaining messages can clear them with `PlayHost::discard_play_messages`. `ChannelError::OutputOverflow` reports discarded console bytes.

## Update profiling integrations

Use distinct regular files for CSV, trace and frame timing reports. Two hard links to the same file conflict. `EngineApp::start_capture_with_host_output` returns `Result<Option<HostOutput>>`. The writer implements `std::io::Write` and keeps the report file reserved for that app across capture replacements. Flush it before dropping it.

- `engine_audio::load_resident_timed` returns the clip result, source I/O duration and decode duration in one pass. `load_resident` remains available. Load timings are process-wide.
- For asynchronous GPU timing, request a token from `Markers::begin_gpu_frame` at submission. An active CSV capture supplies a token. Call `GpuFrame::finish` with elapsed nanoseconds after readback. Results are tied to the submitting app and capture. Late older samples cannot overwrite newer ones.
- `ENGINE_PROFILE_TRACE` requires the `trace-export` feature. `ENGINE_PROFILE_CSV` captures one row per tick. Each file stops growing at 64 MiB.

## Read the reference frame reports

Three scenes now have [recorded work counts](profiling.md). Every measured frame must include the required geometry and fullscreen passes. `ViewReport::fullscreen_draws` includes two late presentation copies. The separate `prf_frame_gate` timing example needs hardware timestamp support and reports a GPU timing upper bound.

## Check world coordinates

Use absolute world coordinates for [navigation goals](navigation.md), links, crowd targets and environment query results. An MCP route can report `reached` while `partial` is true. A navigation agent using `CharacterController3D` walks across links without jumping and ignores agent avoidance.

When a crowd agent accepts an explicit goal, `navigation.repathed.target` holds the requested absolute point, even if the path ends at a nearby walkable point. An automatic reroute sends only `reason: "invalidated"`. Retain the last requested goal or read `CrowdAgent.target` when you need it. The crowd agent’s `navigation.arrived.position` is local. Add the current origin before comparing it with the absolute endpoint.

Use a perceived actor’s last known blackboard position and a smart object’s `position_key` directly as absolute goals. An origin shift preserves the last observation even before the next perception update. Native perception records and events use the local frame of their update. Report noise and damage positions in the local frame at emission. If the origin changes before delivery, perception converts those positions to the new frame. Other event consumers receive the original payload.

Fixed bodies, including terrain colliders, move in the live query world before the new origin becomes visible. Only moving bodies count toward `ShiftReport.bodies`. Unparented rig roots receive the pose offset and children inherit it. Rigs without external parents retain their bound rest origin across clip overrides.

## Update animation hosts

If a game subscribes to [animation state events](animation-graph.md), size the event queue for required clip, enter and exit events. Those still return `event.capacity` when the queue fills. Optional `animation.state.update` events use the space left after navigation, physics and skinning. Inspect `simulation::dropped_animation_state_updates(world)` to spot updates skipped since the last simulation install or reset.

Native animation hosts that move the world origin should call `GraphPlayer::shift_world_origin` with the new origin minus the old one before the next world-space update. Explicit foot targets release the lock and exclude that foot from grounding until the goal is released.

## Verify before switching players over

Build your game against the pinned dependency and run a packaged copy outside the development checkout. Confirm that the launch scene, saved game and optional asset packs load. Test online sign-in and reconnection against a staging server if your game uses those services. Keep test writes separate from player data.

If the upgrade fails, stop the new build and return to the previous game revision, lockfile and compatible server. Restore the matching store backup in the test environment. Reconcile any new player data before considering a production restore.
