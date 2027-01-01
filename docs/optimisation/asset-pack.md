# Reading packaged graphics

Packaging validates the staged project and cooks every declared mesh and texture.
An authored LOD is a separate mesh ID. The source stays in the package for CPU
consumers and the eager loaders. Models, animations, dynamic geometry and texture
streams stay on their existing paths. Packaging requires additional disk space
for the uncompressed data, row padding, mip chain and index. A name collision
fails staging. Use a fresh private staging directory for each cook. On Unix,
the finished pack receives mode 0644 before publication. Source permissions
stay unchanged. Directory exports retain source modes, so other accounts
also need read access to the packaged originals to check freshness.

For content roots, register the mount on the staged project, then call
`engine_project::content::graphics::cook(&project, "@mount/id")` for each
requested asset. Runtime mounts are unknown to the standard package command.
The output goes into the project root, leaving mounted files untouched.
The filename is `graphics-<BLAKE3 of full UTF-8 ID>.pack`.

## Worker contract

1. Call `Pack::open(&project, id)` on an I/O worker. This checks the source by
   streaming all its bytes through BLAKE3. Cache `digest()` only for that source
   generation. `Pack::open_known(&project, id, digest)` checks resolution and the
   index without reading the source payload. Invalidate on edits, mount changes
   and package changes. Discard completions for a retired generation.
2. Use `layout()` for bounds and allocation sizes. Account for descriptor and
   digest storage with `metadata_bytes()` in addition to the pack object.
   Filter `chunks()` by stream. Reserve each chunk's bytes against the global
   staging budget before reading. A single chunk uses at most 65,536 bytes.
3. Call `pack.read(index, &mut staging)`. Submit only the verified prefix on
   success. For a mip, divide offset and byte count by pitch for starting row
   and row count. For buffers use the byte offset directly. Release staging
   after transfer completion. Never expose a partially loaded asset on failure.
4. Missing or rejected packs return errors. The existing `load_mesh` and
   `load_texture` paths remain available for explicit eager fallback. Both
   fallback and cooking require full source decode. The pack API owns no
   scheduler, GPU storage or residency policy.

## Version 2

A 1,024-byte header holds a 32-byte BLAKE3 checksum of the remaining
space-padded JSON, which contains version, source digest and layout. Bounds
and counts follow the source loaders. Offsets and lengths derive solely from
validated dimensions, strides and the fixed window. Payloads follow in order.

- Meshes store 48-byte little-endian EngineVertex records with zero normals
  when absent, optional float2 UV2 and u32 indices. Metadata includes the
  local bounding box and normal flag.
- RGBA8 rows are zero-padded to multiples of 256 bytes. Each successive
  mip halves each dimension rounded down to at least one pixel. Center
  sampling from the original matches desktop material residency. Select
  linear or sRGB views according to the material.
- A texture whose sides are both multiples of four stores the same mip chain a
  second time as 16-byte 4x4 blocks, after the RGBA8 levels, in rows padded to
  multiples of 256 bytes. The layout names the format. `Bc7` keeps four
  channels. `Bc5` keeps red and green and requires an ID used only as the direct
  string value of `normal_texture`, apart from its asset declaration.
  References from scripts or native code are not seen. Partial blocks of small mips repeat
  the edge texels. Other sizes stay RGBA8 only.
- Blocks come from the 8-bit PNG and PPM decoders. A float (HDR, EXR) texture
  must use an uncompressed float layout and never BC7 or BC5.

A version 1 pack is rejected as stale; package again.

Cooking and measurement scan once per batch. They check the manifest, startup
scene, declared scenes, prefabs, partitions and their cells, material graphs,
bitmap fonts and tilesets regardless of suffix. They also check standalone JSON
in the tree that packaging copies, excluding generated folders such as
`.derived`, `build` and `target`. Packaging scans before creating its launch
manifest alias. Links and reparse points are never traversed.

The scan allows 32 directory levels, 65,536 visits including explicit
references, 16 MiB of relative paths and 128 MiB of document input. Standalone
JSON documents have a 64 MiB cap. Declared documents keep their loader limits.
An incomplete scan, including a parse error or an exceeded budget, warns once
and selects BC7 for every aligned texture. Unaligned textures stay RGBA8.

## Block textures at run time

The runtime uses `engine_project::content::graphics::load_for_render` to decode
each texture once. When a pack exists, its source digest must match the exact
bytes decoded. The runtime keeps the returned `TextureAttachment` guard alive.
Frames held beyond runtime teardown still have their decoded RGBA8 pixels.

Loaders that already have pixels can call `graphics::attach(&project, id, &texture)`.
This re-decodes the file and checks pixel equality. Keep the returned
`Option<TextureAttachment>` in a named binding for as long as uploads need it.
A refresh immediately hides the previous chain. Only the latest refresh can
publish verified blocks, and a failed refresh leaves the source on RGBA8.

The engine's device request takes `TEXTURE_COMPRESSION_BC`
where the adapter has it. The eager 3D renderer uploads attached BC7 mip chains
for base colour, metallic-roughness and normal maps when the device enables BC.

Only a built-in lit 3D normal binding uses an attached BC5 mip chain. It reads
linear red and green and reconstructs positive Z. RGB maps keep the stored
blue channel, including zero. If a script binds the same BC5 asset as a colour,
metallic-roughness map or custom shader input, that binding uses the decoded
RGBA8 base level. The renderer caches both representations while both are in use.

Missing blocks and devices without BC support also use the decoded RGBA8 base
level. Texture streaming continues to use RGBA8.

## Measure a project's texture payloads

```text
cargo run --release --locked -p engine-desktop --example prf_block_textures -- path/to/project.json
```

`graphics::measure_all` includes every declared texture. The command compresses
in memory, writes nothing and reports separate byte counts per texture and in total.

- Padded pack payloads include the full RGBA8 mip chain plus any extra BC
  ranges. These exclude headers and checksums. The older `measure` API keeps
  `rgba8_upload` and `block_upload` as names for these padded lengths.
- The equal-mip comparison uses tightly packed texels for both chains. The
  base-level error covers the channels retained by each block format, in 8-bit steps.
- Eager estimates count one upload per asset. With BC disabled each uses the
  decoded RGBA8 base level. With BC enabled, four-channel bindings can upload
  BC7 chains. A built-in lit normal can also upload a BC5 chain. A 7×5 texture
  contributes 140 bytes to every eager total and 2,048 bytes to the padded pack.

These estimates exclude streaming, actual scene use, simultaneous bindings,
driver overhead and physical memory allocation.

The trailer contains one BLAKE3 digest per chunk and a final digest covering
header and digest table. Opening checks exact length and the index. Payload
integrity is checked on demand, including padding. These checks detect
accidental corruption. They do not authenticate an untrusted package author.

## Measure a rendered texture

Run this ignored test from the workspace root on a BC-capable adapter. Check
that exactly one test runs and prints the adapter, both formats and image error.
An unavailable adapter or missing BC support fails the test.

```text
cargo test --locked -p engine-desktop --lib renderer::scene3d::upload::tests::measurement::bc7_scene_payload_and_image_error -- --ignored --exact --nocapture
```

The desktop renderer draws the `blocks` fixture's unlit triangle at 128×128
with the 32×16 `colour` gradient. Dropping its cooked attachment selects the
RGBA8 fallback on the same device with the same frame. The declared normal
map stays unused. The test checks the following expected payloads.

| Resource format | Resident mip bytes, largest first | First upload | Cached draw |
| --- | --- | ---: | ---: |
| `Bc7RgbaUnorm` | 512, 128, 32, 16, 16, 16 | 720 bytes | 0 bytes |
| `Rgba8UnormSrgb` | 2,048 | 2,048 bytes | 0 bytes |

The test counts the slices passed to successful material uploads, then reads
every mip back and compares the unpadded bytes to the input. Resident bytes
describe logical texel or block storage. Counts exclude pack and staging
padding, other GPU resources, bus traffic and physical allocator overhead.

Image error uses the final sRGB readbacks. The test compares RGB wherever
the RGBA8 frame differs from a draw without the texture (at least 1,024
pixels). It reports the maximum channel error and requires a nonzero RGB
root mean square error at most 8 in 8-bit steps for this lossy gradient.
The untextured control must exceed that bound. The remaining pixels must
match, and each cached draw must reproduce the first image. This checks one
BC7 material, with no streaming or BC5 bindings.

## Hosted checks

Pending execution on CI. Run `cargo test --locked -p engine-project-core content::graphics`.
For the CPU replay run
`cargo run --locked --release -p engine-project-core --example opt_asset_pack`
and append `-- --full` for 4096 by 4096 instead of 256 by 256.
The [replay protocol](timings.md) compares full PNG decode to opening a known
generation and reading all base chunks. Both hash the same unpadded pixels
(the fixture widths already align). Work counts loader calls or chunk reads.
This excludes initial source verification and GPU upload. No adapter is
required. The fixture does not measure peak process memory or establish a
performance gain.
