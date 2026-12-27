---
section: Fixed
---
- A shader the graphics compiler rejects while ray tracing, path tracing or the DLSS composite builds its pipeline now fails that step: ray tracing reports itself unavailable or the frame falls back as for other setup failures. Before, the error was not reported by the call that built the pipeline.
