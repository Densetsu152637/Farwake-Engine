---
section: Changed
---
- A 3D or 2D frame whose materials did not change no longer composes, parses, validates or hashes WGSL source on the CPU. An invalid custom shader is still rejected with the same error on every frame that uses it, and an edited source is validated again.
