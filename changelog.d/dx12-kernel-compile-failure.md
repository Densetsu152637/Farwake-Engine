---
section: Fixed
---
- A shader the graphics compiler rejects while ray tracing, path tracing or frame generation builds a pipeline no longer enters the device's error log. Ray tracing and path tracing fall back with a reason, a rejected denoiser leaves its effect noisy, and a rejected DLSS composite still fails each frame that needs it.
