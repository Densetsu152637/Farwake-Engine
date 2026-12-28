---
section: Changed
---
- The built-in render passes, the features added together and the mesh, terrain, foliage and water pipelines are created on several threads, so a `PipelineFeature::prepare` may no longer rely on another feature's `prepare` having run. On DirectX 12, a program that is not a package may name a DXC library in `ENGINE_DXC_PATH`. New examples measure the first lit frame (`prf_dx12_startup`) and the pass time and image difference of the cloud resolutions (`prf_cloud_quality`); the default cloud resolution is unchanged.
