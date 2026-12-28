---
section: Changed
---
- Desktop interpolation keeps sheared shapes intact as they move and snaps to the current pose if the shear changes. Newly visible meshes start at their current position. Camera cuts reset temporal history even across pause and resume.
- `SceneRenderFrame.mesh_options` and `mesh_motion` now use copy-on-write maps. To migrate v0.12 maps, convert both sets of string keys to `DrawId` and wrap options values in `Shared<MeshDrawOptions3D>`. Keep `MotionSnapshot` values unchanged. Collect each `BTreeMap` and wrap it in `Shared` with `.into()`. Use `Default::default()` for empty maps and `.iter()` to borrow entries.
