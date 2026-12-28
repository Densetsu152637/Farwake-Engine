---
section: Added
---
- Package again to generate version 2 graphics packs. The runtime attaches verified BC7 and BC5 mip chains alongside RGBA8 pixels. On BC-capable devices the eager 3D renderer uses BC7 for four-channel maps and BC5 for built-in lit normals. Other uses of a BC5 source and devices without BC support keep RGBA8. Custom loaders must retain the guard returned by `graphics::attach` (prf-block-textures).
