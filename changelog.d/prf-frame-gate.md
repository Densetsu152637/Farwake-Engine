---
section: Added
---
- A frame work gate fails `cargo test --workspace` when the reference scenes compose more shaders, allocate more or draw more per frame, and the `prf_frame_gate` example reports their CPU and GPU frame time at 3840 by 2160 (docs/profiling.md). New: `engine_render_pipeline::shader::composition_count` and `ViewReport::fullscreen_draws`.
