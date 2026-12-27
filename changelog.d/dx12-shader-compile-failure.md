---
section: Fixed
---
- A shader that the DirectX 12 compiler rejects now fails the call that builds its pipeline: in the wgpu backend, the render pipeline and its features, GPU skinning and GPU acoustics. Before, that call did not report it; in the backend every later call then failed.
