# CPU profiling

CLI run reports include `profile`. MCP `project_run_headless` exposes the same
aggregates and newest 32 retained frames, with `profile_frames_truncated` marking
summary trimming. Each telemetry object (`profile`, `network`, `input_devices`)
is capped at 64 KiB; oversized objects become null and are named in
`telemetry_omitted`. Absent optional services are null without an omission entry.

`EngineApp` measures actual CPU wall time with `std::time::Instant`. It retains
the newest 120 simulation ticks by default. This telemetry never changes the
fixed `Time.dt`, `Time.elapsed` or `Time.tick` used by gameplay.

```rust
use engine_core::{EngineApp, Stage};

let mut app = EngineApp::new();
app.set_profile_capacity(240)?;
app.schedule_mut(Stage::Update).add_systems(|| { /* game work */ });
app.run_fixed(300, 1.0 / 60.0)?;
let profile = app.profile();
assert_eq!(profile.frames.len(), 240);
assert_eq!(profile.frames_dropped, 60);
# Ok::<(), engine_core::Error>(())
```

`ProfileSnapshot` and its nested records implement `serde::Serialize`. The
snapshot has schema 1 and copies the retained history, so inspecting or exporting
it does not consume measurements. Frames are ordered oldest to newest.

Each frame records its simulation tick, measured `duration_ns`, success status,
executed stages and live entity counts for the simulation and render worlds.
The counts include ECS internal entities, not just authored game objects; they
sum archetype lengths rather than allocated entity slots, so despawns reduce them.
Counting and snapshot serialization happen outside the measured frame interval.
Frame timing begins after startup and advancing simulation time, and covers
Update, PostUpdate (including the fallible service hook), Extract, Render and
tracker maintenance. If a stop request runs Shutdown
inside that tick, that stage is included too.

Stage aggregates include Startup and Shutdown even when they run outside a tick.
Each aggregate records calls, returned failures, total, maximum and most recent
nanoseconds. A failed schedule initialization is recorded with its actual elapsed
time; the original error still propagates and marks the app failed. A partial
frame contains only stages that executed. Rejected deltas and failed startup
produce no invented frame. Panics remain panics and do not promise a completed
profile sample or recovery.

`set_profile_capacity` accepts 0 through `MAX_PROFILE_CAPACITY` (10,000). Shrinking
evicts the oldest samples immediately; zero disables frame retention while
preserving stage aggregates and total frame/failure counts. Invalid capacities
return an error without changing the prior configuration. Counts and nanoseconds
saturate at their integer limits. Retention is bounded independently of run length.

These are **CPU stage measurements**, not GPU timestamps, per-system costs,
allocator statistics, or presentation frame rates. A Render stage can submit GPU
work that finishes later. Desktop input, image capture, host drawing, pacing and
audio device callbacks outside `EngineApp::tick` are not measured here; for the
presentation of a windowed run see [below](#frame-timing-of-a-windowed-run). Project
`NativeScript` callbacks and event delivery run before the core tick and are also
outside these stage measurements. Instrumented
code has clock, counter and retention overhead; use comparable release builds for
performance comparisons. The native `Instant` clock also does not provide a
browser runtime; the WebAssembly CI job checks compilation only.

Run `cargo test -p engine-core --test profiling` for actual elapsed-work,
bounded-retention, resizing, failure, stop and entity-lifetime coverage.

Capture: set `ENGINE_PROFILE_CSV` (one row per tick, 64 MiB cap) or, with the engine-core `trace-export` feature, `ENGINE_PROFILE_TRACE` (Chrome Trace Event Format) to a file path; game markers come from `EngineApp::markers()`.

## Frame timing of a windowed run

`ENGINE_FRAME_TIMING=<file>` makes the desktop runner time every presented frame and write a
JSON report when the run ends:

```bash
ENGINE_FRAME_TIMING=timing.json ENGINE_PRESENT_MODE=immediate \
  cargo run --release --manifest-path examples/programmable-world/Cargo.toml --features desktop -- --window
```

Unset or blank turns it off, which costs one `Option` check per hook: no clock is read and no GPU
query exists. The file is created (and truncated) before the window opens, so a bad path fails at
once. It is written when the window closes, the tick limit is reached or the run ends with an
error; killing the process leaves it empty. Headless runs ignore the variable.

Each entry of `frames` is one presented frame, in nanoseconds:

| Field | Measures |
| --- | --- |
| `frame`, `ticks` | Zero-based index, and the fixed ticks run before it |
| `simulation_ns` | CPU time of those ticks without `sync_wait_ns`: input sampling, host services, `Runtime::tick` with its Extract and Render stages, the submission of the particle simulation, accessibility and event capture |
| `sync_wait_ns` | Time the main thread waited for the render thread to finish the previous frame; zero without a [render thread](rendering-architecture.md#render-thread) |
| `extraction_ns` | CPU time of the sprite extraction of the last two ticks, the interpolation and the scene extraction |
| `present_cpu_ns` | CPU time of `present_scene` without the next field: encoding, submission, `present`, waits for a free frame in flight, and the pacing sleeps of frame generation |
| `acquire_wait_ns` | Time `present_scene` blocked acquiring the swapchain image; under vsync most of the frame |
| `gpu_span_ns` | GPU time from the acquire to the end of the frame's drawing. The GPU may idle in between while the CPU still encodes, so this is an upper bound of the GPU work, and close to it only when the GPU is the bottleneck |
| `frame_ns` | Time since the previous frame's `present_scene` returned |
| `input_to_present_ns` | From the first key or mouse press this frame is the first to show, as delivered by the event loop, until `present_scene` returned. Time the press waited in the operating system's queue, and the time to reach the display, are not included |

`context` says what was measured: the adapter, driver, graphics API, present mode and window
size. On DX12 `context.dx12_shader_compiler` names the shader compiler and, for FXC, the reason
([decision](decisions/dx12-shader-compiler.md)); on other APIs it is null.

With a render thread (`pipelined` is true in the report) the phases of one frame overlap those of
its neighbours: `present_cpu_ns` and `acquire_wait_ns` of frame K run beside the first tick of
frame K+1, so the phases of a frame no longer add up to `frame_ns`. `simulation_ns` then leaves out
the Render stage of the last tick, which runs on the render thread before the present and is in
neither field. `ENGINE_PIPELINED=0` and `1` measure one binary both ways.

The last three can be null. `gpu_span_ns` is null without timestamp queries (the optional wgpu
features `TIMESTAMP_QUERY` and `TIMESTAMP_QUERY_INSIDE_ENCODERS`, requested only while timing is
on; `context.gpu_timestamps` tells), for frames drawn by DLSS Frame Generation, and when eight
earlier frames still wait for their result. The GPU work of the particle simulation is outside it.
`frame_ns` is null for the first frame and after a gap (occluded, suspended or resumed window, or a
frame that could not be presented). `input_to_present_ns` is null for a frame without a new press.

`all_frames` and `frames_with_ticks` summarize the same measurements in milliseconds (`count`,
`mean`, nearest-rank `p50`, `p95` and `p99`, `max`). Use `frames_with_ticks` for the simulation
cost: on a display faster than 60 Hz most frames run no tick. Both leave out the first
`warmup_frames` (120) frames. The report keeps the newest 65,536 frames and counts the rest in
`frames_dropped`. `context` names the adapter, driver, backend, present mode and window size at the
end of the run, and `debug_assertions` marks a build whose numbers are no baseline.

Timing adds a few clock reads and two small GPU submissions to each frame. The timestamp features
it requests also turn on the GPU timestamps of the light-cluster pass (`engine.lights.clusters`),
which are written and read back whenever the previous readback has finished. So compare only runs
that both have timing on. The baseline of the render-pipelining work, with its commands, is in the
[render pipelining decision](decisions/render-pipelining.md#baseline).

## Frame time of the reference scenes

```bash
cargo run --release -p engine-desktop --example prf_frame_gate
```

The example renders each reference scene 120 times offscreen at 3840 by 2160 (after 16 warm-up
frames) and prints median and 95th percentile times in milliseconds. It needs a graphics adapter
with timestamp queries inside encoders and refuses a software adapter. `ENGINE_RENDER_BACKEND`
does not apply to it; wgpu picks the adapter.

- `cpu`: the render call.
- `gpu`: the span between timestamps submitted before and after the call. As with
  [`ENGINE_FRAME_TIMING`](#frame-timing-of-a-windowed-run), it is an upper bound of the GPU work,
  close to it only when the GPU is the bottleneck.
- `complete`: from the start of the call until the GPU is idle.

Compare only release builds on the same machine. The scenes are defined in
`crates/engine-render-pipeline/tests/support/frame_scenes.rs`:

| Scene | Contents |
| --- | --- |
| `instanced` | 1024 unlit instances of one mesh |
| `lit-shadows` | 256 lit meshes of four kinds, a shadowed directional light and eight point lights |
| `screen-effects` | 16 lit meshes, a shadowed directional light, post-processing, screen-space reflections and a decal |

## Frame work gate

`crates/engine-render-pipeline/tests/frame_gate.rs` renders the same scenes at 640 by 360 on
wgpu's noop backend and fails when a count rises above the committed `BASELINE`:

- shader compositions, both while the pipeline warms up and in steady frames,
- geometry instances and total draw calls per frame. The draw count includes
  the fullscreen draws issued by output, SSR, decal, post, tonemap and
  presentation passes (`ViewReport::fullscreen_draws`),
- heap allocations on the rendering thread, using the median of eight frames.
  Averaging the two middle counts keeps an extra allocation on alternate frames
  visible while limiting the effect of a single allocation spike.

Both the timing report and the gate check each frame before combining the samples.
Every scene must submit its full mesh count, issue geometry draws and run all
required features. The instance total must match one opaque pass over all meshes
plus every additional geometry pass. Both shadowed scenes require four sun
cascades. They supply no visibility data, so each cascade draws every mesh on
every frame without reusing the shadow atlas. The decal in `screen-effects` also
requires a normals prepass, and SSR requires a surface-material pass.

Each frame also needs the exact fullscreen draw count below. The first two
scenes draw the output once. In `screen-effects`, the tonemap replaces that
output draw and the decal, SSR and grading composite each add one draw. All
three scenes keep late presentation enabled. It copies the retained display
to the composite target and the composite to the final output, even without
overlays. Those two copies count separately from the scene passes.

| Scene | Required geometry instances per frame | Fullscreen draws (scene + presentation) |
| --- | ---: | ---: |
| `instanced` | 1,024 × 1 = 1,024 | 1 + 2 = 3 |
| `lit-shadows` | 256 × 5 = 1,280 | 1 + 2 = 3 |
| `screen-effects` | 16 × 7 = 112 | 4 + 2 = 6 |

A single aborted or incomplete frame fails the run, even if its shadow draws
alone account for more instances than the number of submitted meshes.

The gate runs in `cargo test --workspace` without a graphics adapter. It fails if a
counter stops working. To match CI, set `RUST_LIB_BACKTRACE=0` for both workspace
tests and standalone runs of the gate. Otherwise, `RUST_BACKTRACE=1` also enables
library backtraces, and their allocations count toward the frame budget. CI keeps
`RUST_BACKTRACE=1` for panic reports.

To run the gate alone, use the following command.

```bash
cargo test -p engine-render-pipeline --test frame_gate -- --nocapture
```

### Updating the baseline

A change that adds draws, compositions or allocations on purpose replaces the `BASELINE` rows with
the ones the failing test prints (with `--nocapture` it prints them when passing too, to commit a
lower count), in the same commit, and says in the commit message why the frame now does more work.
A new or changed reference scene changes its row the same way. Allocation counts include wgpu's
own, so a wgpu upgrade can move them. A row of `None` has never been recorded and fails.

## Capture of a run

The generated game's headless and windowed runs read capture paths from the environment.
Project files cannot select outputs. Unset or blank variables capture nothing. The game
opens and checks the files before loading the project or configuring gameplay. An invalid
destination stops startup there. Existing files are truncated when the new runtime takes
ownership, so a failed project load leaves earlier reports intact. New files may remain empty.

| Variable | Writes |
| --- | --- |
| `ENGINE_PROFILE_CSV=<file>` | One CSV row per tick, streamed during the run |
| `ENGINE_PROFILE_TRACE=<file>` | A Chrome trace (Trace Event Format, for `chrome://tracing` or Perfetto) of the markers, counters and thread names, written at shutdown. It needs the `trace-export` feature of `engine-core`. Both `engine` and `engine-desktop` forward that feature. Without it the run fails at start. |

A native host can pass a closure that loads the project and builds a fresh runtime to
`engine_desktop::load_with_capture(headless, load)`. Configure the returned runtime and
pass it to `run` or `run_with_services` with the same headless setting. The runner reuses
the open files, including the window's frame report. Hosts that pass a prebuilt runtime
directly to the runner start environment capture there. To time earlier loads, use
`load_with_capture` or enable `EngineApp::set_load_timing` before project construction.

A native host can call `EngineApp::start_capture` with its own paths. Each output needs a
distinct file, including the window's `ENGINE_FRAME_TIMING` report. The runner checks the
opened files before truncating them, so two hard links to one file also fail at startup.
Native hosts with a separate report can use `EngineApp::start_capture_with_host_output`
to check and open all three files together. The returned `HostOutput` implements
`std::io::Write`. The app keeps that file reserved across capture replacements until
the host drops the writer. This also protects the desktop report when a startup hook
changes the CSV or trace destination.

Replacing a capture finishes its files and starts a fresh interval. A CSV-only interval
keeps counters without collecting trace events. Manual recording with `Markers::set_enabled`
has its own event buffer, available through `Markers::take`. On a pipelined stop the CSV
includes the final update even when the previous render job stops the app before extraction.

Each file stops growing at 64 MiB. Rows or events past the cap are dropped; the CSV logs a
warning with their number, and the trace records it in `otherData.omittedEvents`.

The CSV starts with the columns `frame,frame_ms,cpu_ms,gpu_ms`: the tick number, the time since
the previous row, the CPU time of the tick, and the GPU time of the newest submission whose
result arrived since the previous row. Older results arriving late are discarded. Then follows
one column per counter known at the first row
(`EngineApp::markers`), and `other`, which holds counters that appeared later as
`name=value` joined by `;`.

`gpu_ms` is filled only in a windowed run on an adapter with the `TIMESTAMP_QUERY` and
`TIMESTAMP_QUERY_INSIDE_ENCODERS` features, which a CSV capture requests by itself;
`ENGINE_FRAME_TIMING` is not needed. It is empty in a row for which no new GPU time arrived, in
a headless run and for frames drawn by frame generation. With both reports enabled the CSV
uses the window's existing timestamps. For a native host, call `Markers::begin_gpu_frame`
at submission and `GpuFrame::finish` with the elapsed nanoseconds when they arrive.
Results belong to the submitting app and expire when that capture ends.

A capture also turns on load timing: `EngineApp::load_timings` then holds the file read and
decode time of each mesh, texture, font, audio clip, animation clip, string table, navmesh,
tileset, tilemap, terrain and foliage load. Load timing is process-wide. It stops when the
last capture ends unless the host enabled it separately with `EngineApp::set_load_timing`.

For a resident audio clip, read time covers the decoder's own file checks, open, handle
clones, seeks and bounded reads. Decode time excludes those operations. A failed load
that receives no payload bytes reports zero decode time. Enabling timing adds no file pass.
