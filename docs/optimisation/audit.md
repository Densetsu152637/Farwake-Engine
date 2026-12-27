# Engine performance audit, December 2026

The owner measured about 233 ms per frame for the loading screen at 3840 × 2160 and asked where the engine loses performance. This page records what was measured, what was only read in code, and what follows. The work is tracked in the [performance plan](../plans/performance/plan.md).

## Method

All GPU timings ran alone on a Windows 11 PC with an RTX 5080 (driver 621.47), offscreen, from release builds unless noted. CPU time covers scene recording and submission. "Complete" ends when the device is idle, so CPU and GPU do not overlap as they can in a window. Stack samples were taken about every millisecond on the main thread. Seven areas of the code were also read by separate reviewers, whose 70 findings were checked by others: 59 stood, 8 were refuted and 3 stayed open. Findings without a number below come from reading and are not measured.

## Measured causes

| Cause | Before | After | State |
| --- | --- | --- | --- |
| `ocean-path` film recomputed cloud noise and light for every pixel | 249 ms per 4K frame | 11.4 to 12.0 ms | Merged |
| The same film drew one fixed random sample per pixel, visible as grain | 3.94 (Laplacian deviation, left cloud) | 0.80, default ocean 0.84 | Merged |
| Every 3D frame composed, parsed and validated the lit WGSL source again | 8.1 to 9.5 ms CPU with 4 meshes, 82% of the main thread | 0.6 to 0.8 ms | Merged |
| The whole shader source was hashed for every mesh of every frame | 13.1 to 13.7 ms CPU with 1,000 meshes, both causes together | 1.6 to 1.8 ms | Merged |
| The lit shader called the per-light code from four places, and native Vulkan lost the device | Fails at 64 × 64 | One light loop renders the scene at 960 × 640. The cause inside the driver is suspected, not proven | Merged |
| DirectX 12 compiles built-in shaders one after another on first use | First lit frame 9 to 22 s with DXC, over 150 s with FXC | | Planned |

The 233 ms frame was the offline film bake, not the live renderer. It was limited by shader arithmetic: GPU load was about 99% while memory traffic stayed near 3%. The API made no difference (250.3 ms with Vulkan, 250.0 ms with DirectX 12), so wgpu overhead was not the cause.

The second cause affects every game with a 3D mesh. At 120 Hz a frame has 8.33 ms, and repeated shader validation alone used most of it. The before and after runs alternated twice in one session at 3840 × 2160 on DirectX 12. The complete four-mesh frame fell from 8.8 to 10.2 ms to 1.2 to 1.4 ms, and the 1,000-mesh frame from about 42 ms to 31 ms.

## Reference timings

Taken before the two shader repairs.

| Scene, 3840 × 2160 | CPU | Complete |
| --- | --- | --- |
| 2D example, no meshes (DirectX 12) | 0.15 ms | 0.23 ms |
| Four meshes, three lights (DirectX 12) | 6.9 ms | 7.6 ms |
| Four meshes at 1920 × 1080, separate run (DirectX 12) | 8.9 ms | 9.1 ms |
| 1,000 overlapping copies of those meshes (DirectX 12) | 12.5 ms | 41.2 ms |
| Path-traced camera, five meshes, half resolution, one sample (Vulkan) | 0.57 ms | 0.91 ms |
| Default ocean film | | 41.2 ms |
| `ocean-reuse` film | | 22.2 ms |

The copies overlap heavily and include large floors, so that row shows overdraw and shadow cost. It does not describe a typical scene.

## Gaps found by reading

Ordered by expected effect on a game at 4K and 120 Hz.

1. **3D motion runs at 60 Hz.** The simulation ticks at 60 Hz and only 2D draws are blended between ticks. A 120 Hz display repeats each 3D pose while paying for the full frame. The scene is also extracted again on redraws without a tick.
2. **One distant shadow caster disables shadow batching.** When any caster uses a coarser level of detail, every caster is drawn separately in every shadow view, at full detail.
3. **Native 4K is the only default.** The temporal upscaler exists but is off, and there is no dynamic resolution.
4. **Textures are uncompressed with one mip level.** There is no BCn encoder. Mips exist only for streamed and cooked textures.
5. **Mesh levels of detail are never generated.** The generator exists and nothing calls it, so distant meshes keep all their triangles.
6. **Clouds march every pixel by default**, although a reduced temporal path exists.
7. **Blended light probes give each mesh its own material**, which stops batching and fails above 4,096 meshes.
8. **Foliage shadows** test every cell and copy the level tracker for each shadow tile.
9. **Extraction copies names and materials** for every visible mesh in every frame.
10. **Ray tracing denoisers** use nine 128-bit targets each, even for single-channel signals.
11. **No automatic check** would have caught any of this. CI measures no frame time.

## Checked and rejected

- A finer light cluster grid for 4K. Clusters divide the view volume, so lights per pixel do not grow with resolution.
- One code generation unit. Earlier measurements slowed extraction by 15 to 24%.
- The experimental GPU skinning path, which is slower than the CPU because it waits for a readback.

## Not covered

Window presentation, HDR output, video decoding, and the audio paths were not measured. No game with production content was profiled. Lit scenes on native Vulkan have not been timed since the device loss was repaired.

## Checks after the repairs

The ignored graphics tests of nine crates ran on DirectX 12 with one test thread. One failed: `an_oversized_uniform_fails_only_its_own_call`. It showed a defect that predates this work: after the DirectX 12 compiler rejected one shader, every later call reported the same error. It is repaired in the wgpu backend, the render pipeline, GPU skinning and GPU acoustics, and `gpu_limits` and `gpu_pipeline` pass. `a_decoded_video_frame_shows_on_a_sprite` needs `ENGINE_VIDEO_FFMPEG` and `ENGINE_VIDEO_FFPROBE`, and passed once they were set. Running `gpu_fog` with four test threads deadlocked, so run these tests one at a time. Test files that require Vulkan or DLSS were not part of this run, except the one that renders the lit scene on Vulkan.
