# DX12 shader compiler decision

Decision record of roadmap node `desktop-dx12-startup`. Windows packages may carry
Microsoft's DirectX Shader Compiler (DXC) as `dxcompiler.dll` beside the runtime. The
project owner approved this exception to the rule that a build needs only Cargo on
2026-12-22.

## Problem

On DX12 the window of `programmable-world` opened after 37 s, on Vulkan after 0.7 s.
wgpu used FXC, the compiler that is part of Windows. A trace of its `D3DCompile` calls
showed 74 shader stages compiled one after another on one thread before the first frame.
Terrain, foliage, surface, fluid and mesh shaders took about 10 s each. With DXC 1.8.2502
on `PATH`, the same build opened its window after 7.9 s, then 4.2 s.

These are development measurements on one RTX host. The start time with the pinned release
and the packaged file has not been measured yet.

Players normally do not see this: wgpu lists Vulkan first and takes DX12 only when the
preferred GPU has no Vulkan driver, or when DX12 is asked for.

## Alternatives

| Option | Why not |
| --- | --- |
| Pipeline cache | wgpu has none for DX12 |
| Six FXC threads | 53 s became 22 s for the heavy shaders; still slow |
| wgpu's `static-dxc` | needs another dependency with DXC inside, and has no Windows on ARM |
| Loading screen only | hides the wait instead of removing it |
| FXC without optimisation | slower shaders, and wgpu offers it only with debug flags |

## Choosing the compiler

`GpuContext::open_with` (`crates/engine-render-wgpu/src/context.rs`) decides; the rules are in
`dx12_compiler.rs` beside it.

1. The candidate is `dxcompiler.dll` in the directory of the running executable, given
   to wgpu as an absolute path, or else the file of the [development opt-in](#development-opt-in).
   The working directory and `PATH` are never searched. wgpu's
   default setting does search them, so no engine instance uses it: every other one names
   FXC. That includes `engine-render-rt`, `engine-acoustics-gpu` and the instance that egui
   makes for the editor window (`window_options` in `crates/engine-editor/src/portable/mod.rs`).
2. Without a candidate the instance uses FXC, as before.
3. With the file the instance uses DXC. wgpu has no fallback of its own here: a library that
   does not load removes the whole DX12 backend, and adapters limited to shader model 5.1 are
   not listed. So the engine starts again with FXC when no device could be opened, or when
   FXC lists a DX12 adapter that DXC does not and that wgpu could have preferred to the chosen
   one. The adapter is therefore always the one that FXC gives.
4. The adapters are listed again only when that could matter. A Vulkan adapter of the
   preferred type (the discrete GPU by default) always wins, so that start does no extra work
   beyond loading the library. A machine whose best GPU is an integrated one lists its DX12
   adapters twice more each time it opens a device.

The backends, their order and the default do not change.

A DX12 start logs `DX12 shader compiler` once per process, with the reason when it is FXC.
The same text is `adapter.dx12_shader_compiler` in the screenshot report and
`context.dx12_shader_compiler` in the frame timing report.

### Development opt-in

If a build folder has no `dxcompiler.dll` beside the program, a developer can name one
with the following command.

```sh
ENGINE_DXC_PATH='C:\tools\dxc\bin\x64\dxcompiler.dll' cargo run --release -p engine-desktop --example prf_dx12_startup
```

- The value is the absolute path of a file called `dxcompiler.dll`. Anything else, a relative
  path included, is refused before the file system is asked, and FXC compiles; the log and the
  reports say so.
- A shipped `dxcompiler.dll` beside the executable wins.
- Development overrides require confirmed absence of the shipped DLL and both
  package markers. A failed lookup or an unexpected file type selects FXC and
  reports that the check failed without logging the path.
- A package ignores the variable: a program with `PACKAGE.txt` or `game/project.json` beside
  it only ever loads the library that the package ships. Someone who can set the environment
  of a game therefore cannot make it load a library.
- The reports call it `DXC (the development library named by ENGINE_DXC_PATH)`; the path is
  not logged.

DXC only has to work for the device to open. A shader that DXC rejects later is an error, as
it is with FXC; the engine does not change the compiler of an open device.

## Pipelines on several threads

Since roadmap node `prf-dx12-startup` the built-in passes of `ScenePipeline::new`, the features
of one `add_features` call, and the pipelines of the mesh, terrain, foliage and water paths
are created on several threads, each in the error scopes of its own thread, so a rejected
shader is still reported against its feature. The compiler therefore works on several shaders
at once. A feature's `prepare` must not rely on another feature's `prepare` having run. On the
GL backend all of this runs on the calling thread: wgpu takes one context lock for every GL call
and panics when a thread waits about a second for it, which compiling on many threads can cause.

The time to the first lit frame is measured with

```sh
cargo run --release -p engine-desktop --example prf_dx12_startup
```

Run it once without a sidecar or environment override for FXC, then with
`ENGINE_DXC_PATH` for DXC. The ignored `gpu_prf_dx12_startup` test copies its
executable to a temporary directory for both runs. It uses the explicit library
path or the original test binary's adjacent DLL for the DXC run. This keeps
the FXC control independent of the compiler installed by the graphics suite.

## Features that DXC unlocks

With DXC an adapter can report ray query, mesh shaders, 16-bit and 64-bit types, subgroups,
barycentrics and multiview on DX12. Engine code does not use them there:

- Hardware ray tracing accepts Vulkan adapters only (`adapter_unavailable_reason` in
  `crates/engine-render-rt/src/status.rs`).
- The acoustics ray-query tier accepts Vulkan adapters only and its device keeps FXC
  (`crates/engine-acoustics-gpu/src/device.rs`).
- Nothing in the engine requests the other features, and a wgpu device has only the features
  that were requested.

A game that asks for such a feature itself, through `GpuRequirements`, can now get it on DX12.

## Source and licence

| | |
| --- | --- |
| Release | `v1.10.2611`, `dxc_2026_11_26.zip`, 32,522,444 bytes |
| Address | <https://github.com/microsoft/DirectXShaderCompiler/releases/tag/v1.10.2611> |
| SHA-256 | `c3a3a2ae487b80907671eb2b141749a875fe316f50de228d1bf20eb96374f113` |
| Files used | `bin/x64/dxcompiler.dll` or `bin/arm64/dxcompiler.dll`, and the licence and notice files at the top level |
| Entry names | Microsoft's archive has `\` between folders (`bin\x64\dxcompiler.dll`); the package step accepts `\` and `/` |

The package step ([Desktop packages](../desktop-packaging.md#dx12-shader-compiler)) checks the
whole archive before it reads anything from it. No binary is in the repository.

`dxcompiler.dll` is under the LLVM release licence (NCSA), which allows redistribution when
the copyright notice, the conditions and the disclaimer go with the binary. Each package with
the library has them in `licenses/DirectXShaderCompiler/`. `dxil.dll` is not shipped: DXC
validates its output itself since 1.8.2505, and that file has separate Microsoft terms.

The licence files of the real archive, the notices that it lacks and what each text covers are
in [Licences of the DX12 shader compiler](../desktop-packaging.md#licences-of-the-dx12-shader-compiler).

Checked on the real archive on 2026-12-22: its SHA-256 matches the pin, the x64 library has a
valid Microsoft signature, and it imports only system libraries, so it needs no Visual C++
runtime.

The arm64 library is there too and imports the same four system libraries. No arm64 package
has been made or run yet.

## Updating the pin

Change the constants in `crates/engine-tooling/src/packaging/dxc.rs` and the same values in
`scripts/package/fetch-dxc.sh` (a test compares them), then this page and
[Desktop packages](../desktop-packaging.md#dx12-shader-compiler). wgpu 30 needs at least
1.8.2502. Repeat the licence check for the new archive.
