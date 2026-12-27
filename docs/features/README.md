# Feature comparison with Unreal Engine and Unity

This catalogue lists 1908 capabilities of Unreal Engine 5 and Unity 6 and states which of them Farwake Engine has. It was compiled in December 2026 from the official documentation of both engines. Engine verdicts come from reading the source, not from running every feature. [features.json](features.json) holds the same data for tools.

- **present**: a game can use it now.
- **partial**: a reduced form exists. The table names what is missing.
- **missing**: not found in the source.
- **not-applicable**: a vendor service or format with no meaning here.

| Area | present | partial | missing | not-applicable | Total |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Geometry, terrain and sprites](geo.md) | 24 | 41 | 52 | 1 | 118 |
| [Lighting and atmosphere](lit.md) | 28 | 37 | 54 | 0 | 119 |
| [Materials and textures](mat.md) | 21 | 44 | 52 | 2 | 119 |
| [Render pipeline and cameras](ren.md) | 30 | 25 | 59 | 0 | 114 |
| [Visual effects](vfx.md) | 15 | 34 | 66 | 0 | 115 |
| [Physics](phy.md) | 39 | 41 | 41 | 1 | 122 |
| [Animation](ani.md) | 11 | 25 | 76 | 2 | 114 |
| [Audio and media](aud.md) | 15 | 44 | 62 | 0 | 121 |
| [Gameplay and scripting](gam.md) | 52 | 41 | 29 | 1 | 123 |
| [AI and procedural generation](ais.md) | 26 | 42 | 40 | 0 | 108 |
| [Networking and online](net.md) | 38 | 31 | 53 | 5 | 127 |
| [User interface](uiu.md) | 34 | 46 | 46 | 0 | 126 |
| [Scenes and cinematics](wld.md) | 8 | 44 | 70 | 0 | 122 |
| [Editor](edt.md) | 8 | 43 | 67 | 1 | 119 |
| [Assets, build and quality](ast.md) | 14 | 44 | 56 | 3 | 117 |
| [Platforms and XR](plt.md) | 13 | 22 | 88 | 1 | 124 |
| **All** | 376 | 604 | 911 | 17 | 1908 |

A count of features does not measure quality or depth. Both commercial engines had decades of work by large teams, and many of the missing entries serve film production, mobile stores or consoles. The [gap plan](../plans/feature-gaps/plan.md) orders the work.
