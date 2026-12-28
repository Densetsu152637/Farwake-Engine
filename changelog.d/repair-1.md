---
section: Changed
---
- The marker, load timing and capture items of `engine-core` are public at the crate root.
- `MeshDraw3D` shares its ID (`DrawId`) and material (`Shared<MeshMaterial>`) between the retained record and extracted frames, so copying an unchanged draw no longer copies either.
