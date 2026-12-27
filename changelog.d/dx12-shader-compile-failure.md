---
section: Fixed
---
- A shader that the DirectX 12 compiler rejects now fails the call that builds its pipeline: in the wgpu backend, the render pipeline and its features, GPU skinning and GPU acoustics. Before, the wgpu backend failed that call and every later one, and the render pipeline, GPU skinning and GPU acoustics reported success from the build.
