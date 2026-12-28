---
section: Fixed
---
- Loading animation clips, audio clips, string tables, tile sets, tile maps, terrain and foliage records load timings, and the `engine` facade forwards the `trace-export` feature.
- The runtime attaches the cooked texture blocks of a packaged project, the device takes BC compression where the adapter has it, and the lit shader rebuilds the Z of a two-channel normal map.
- An unchanged scene extraction shares mesh IDs, materials and LOD options instead of copying them per mesh. `MeshDraw3D.id` is now a `DrawId` and its material is `Shared<MeshMaterial>`.
- A tracked mesh that teleports in 3D is no longer blended by its position track, and a redraw that ran several ticks no longer reports a false camera cut.
