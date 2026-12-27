---
section: Fixed
---
- A shader that the DirectX 12 compiler rejects now fails only the call that used it. Before, the wgpu backend reported the same error on every later call.
