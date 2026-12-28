---
section: Changed
---
- Desktop interpolation keeps sheared shapes intact as they move and snaps to the current pose if the shear changes. Newly visible meshes start at their current position. Camera cuts reset temporal history even across pause and resume.
- `SceneRenderFrame.mesh_options` and `mesh_motion` now use `Shared` maps. Frames reuse unchanged visible inputs and copy a map on its first shared edit. In struct literals, use `Default::default()` for an empty map or `map.into()` for an existing `BTreeMap`. To iterate by reference, use `frame.mesh_options.iter()` or `frame.mesh_motion.iter()` instead of `&frame.mesh_options` or `&frame.mesh_motion`.
