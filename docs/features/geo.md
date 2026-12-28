# Geometry, terrain and sprites

[All areas](README.md)

## Mesh assets

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| geo-001 | [Static mesh asset pipeline](https://dev.epicgames.com/documentation/unreal-engine/static-meshes). Import externally modelled rigid meshes as reusable assets placed many times across levels. | Static Meshes | Meshes; Mesh Filter and Mesh Renderer | present | crates/engine-project-core/src/model_import.rs:44 import_model (glTF to mesh assets and prefab); crates/engine-project/src/document.rs:159 instantiate_prefab |
| geo-002 | [FBX mesh import](https://dev.epicgames.com/documentation/unreal-engine/fbx-static-mesh-pipeline-in-unreal-engine). Bring meshes, materials slots, custom collision and authored LODs in from FBX files. | FBX Static Mesh Pipeline | Model import | missing | No FBX reader; no import of custom collision or authored LODs |
| geo-003 | [Extensible asset import pipeline](https://dev.epicgames.com/documentation/unreal-engine/interchange-framework-in-unreal-engine). Customise how imported source files are translated into engine assets through a configurable, scriptable pipeline. | Interchange Framework | Model import with scripted post-processing | missing | No pluggable or scriptable import pipeline |
| geo-004 | [Mesh export round trip](https://docs.unity3d.com/Packages/com.unity.formats.fbx@5.1/manual/index.html). Send engine geometry back out to external modelling tools and re-import the edits. | - | FBX Exporter package | missing | No mesh export to glTF or OBJ |
| geo-005 | [Skinned mesh rendering](https://docs.unity.com/en-us/engine/6000.0/manual/assets-and-media/asset-types/mesh/components-reference). Render meshes deformed by a bone hierarchy for characters and creatures. | Skeletal Mesh | Skinned Mesh Renderer | present | crates/engine-project-sim/src/simulation/skinning.rs:307 evaluate; crates/engine-desktop/src/skin_compute.rs:18 GpuSkin |

## Runtime geometry

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| geo-006 | [Script-generated meshes](https://docs.unity.com/en-us/engine/6000.0/manual/assets-and-media/asset-types/mesh/creating-meshes). Create and modify vertex and index data from code while the game runs. | Procedural Mesh; Dynamic Mesh Component | Mesh API | present | crates/engine-project-core/src/content/mod.rs:24 pub GeometryOverride(Arc<Mesh>); crates/engine-project-core/src/content/loaders.rs:5 Vertex/Mesh (native Rust game code) |
| geo-007 | [Scripted geometry operations library](https://dev.epicgames.com/documentation/unreal-engine/geometry-scripting-users-guide-in-unreal-engine). High-level functions to generate, boolean, remesh and query mesh geometry from visual or text scripts. | Geometry Scripting | ProBuilder scripting API | missing | No boolean, remesh or mesh query library, visual or scripted |

## In-editor modelling

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| geo-008 | [Primitive shape creation](https://dev.epicgames.com/documentation/unreal-engine/modeling-tools-in-unreal-engine). Create boxes, spheres, cylinders, stairs and other parametric shapes directly inside the editor. | Modeling Mode Create tools | ProBuilder shapes | missing | No parametric shape creation in editor or API |
| geo-009 | [Polygon-level mesh editing](https://docs.unity3d.com/Packages/com.unity.probuilder@6.0/manual/index.html). Edit faces, edges and vertices in the editor, including extrusion and topology changes. | Modeling Mode PolyGroup Edit | ProBuilder | missing | No face, edge or vertex editing |
| geo-010 | [UV editing](https://docs.unity3d.com/Packages/com.unity.probuilder@6.0/manual/index.html). Unwrap and adjust texture coordinates on meshes without leaving the editor. | Modeling Mode UVs tools | ProBuilder UV Editor | partial | Automatic lightmap UV2 only; no UV0 unwrap or UV editor |
| geo-011 | [Mesh sculpting and vertex painting](https://docs.unity3d.com/Packages/com.unity.polybrush@1.1/manual/index.html). Sculpt, smooth and paint vertex colours onto meshes with brushes in the scene view. | Modeling Mode; Mesh Paint | Polybrush | missing | No mesh sculpt or vertex paint brushes |
| geo-012 | [Lattice deformation](https://dev.epicgames.com/documentation/unreal-engine/modeling-mode-in-unreal-engine). Bend and reshape a whole mesh by moving points of a surrounding control cage. | Modeling Mode Lattice tool | - | missing | No lattice or cage deformer |
| geo-013 | [Mesh attribute baking](https://dev.epicgames.com/documentation/unreal-engine/modeling-tools-in-unreal-engine). Bake normals, occlusion and other detail from meshes into textures inside the editor. | Modeling Mode Bake tools | - | partial | Only scene lighting into lightmaps; no normal, AO or detail map baking from a high-poly mesh |

## Mesh optimization

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| geo-014 | [Vertex attribute compression](https://docs.unity.com/en-us/engine/6000.0/manual/analysis/graphics-performance-profiling/compressing-mesh-data-optimization). Store vertex attributes at reduced precision to cut memory and bandwidth. | Static Mesh build precision settings | Vertex compression | missing | No packed vertex formats |
| geo-015 | [On-disk mesh compression](https://docs.unity.com/en-us/engine/6000.0/manual/analysis/graphics-performance-profiling/compressing-mesh-data-optimization). Quantise stored mesh data to shrink build size, decompressing when loaded. | - | Mesh compression import setting | missing | No quantised or compressed on-disk mesh data |
| geo-016 | [Asynchronous mesh upload](https://docs.unity.com/en-us/engine/6000.0/manual/analysis/graphics-performance-profiling/loading-texture-mesh-data-asynchronously). Stream mesh data from disk to the GPU over several frames without stalling the main thread. | - | Asynchronous Upload Pipeline | partial | Cooked streamable ranges exist but the renderer does not upload incrementally from them; no per-frame upload budget |

## LOD

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| geo-017 | [Discrete mesh LOD levels](https://dev.epicgames.com/documentation/unreal-engine/creating-and-using-lods-in-unreal-engine). Swap a model for simpler authored versions as it occupies less of the screen. | Static Mesh LODs | LOD Group | present | crates/engine-project-core/src/rendering3d/mesh.rs:10 MeshLods; crates/engine-desktop/src/renderer/scene3d/lod.rs:78 select_level |
| geo-018 | [Automatic LOD generation](https://docs.unity3d.com/6000.2/Documentation/Manual/lod/mesh-lod-introduction.html). Generate reduced-triangle LOD levels automatically from the source mesh at import or in editor. | Static Mesh Automatic LOD Generation | Mesh LOD (Unity 6.2) | partial | Library only: import and editor never generate LOD assets or MeshLods |
| geo-019 | [Shared LOD settings presets](https://dev.epicgames.com/documentation/unreal-engine/static-mesh-automatic-lod-generation-in-unreal-engine). Apply one named LOD configuration to many meshes for consistent reduction settings. | LOD Groups | - | missing | No shared named LOD settings |
| geo-020 | [Skeletal mesh LOD with bone reduction](https://dev.epicgames.com/documentation/unreal-engine/skeletal-mesh-lods-in-unreal-engine). Reduce triangles and bones on distant animated characters, protecting chosen bones. | Skeletal Mesh Reduction Tool | LOD Group with separate skinned meshes | partial | Levels must be hand built in code; no data-driven skeletal LOD, reduction or bone reduction; MeshLods ignored for skinned meshes |
| geo-021 | [LOD cross-fade transitions](https://docs.unity.com/en-us/engine/6000.0/manual/analysis/graphics-performance-profiling/simplifying-distant-meshes-with-level-of-detail-lod/class-lodgroup). Blend or dither between detail levels to hide popping at switch distances. | Dithered LOD Transition | LOD Group fade modes | partial | No dither or cross-fade for mesh or foliage LOD switches |
| geo-022 | [Hierarchical LOD clusters](https://dev.epicgames.com/documentation/unreal-engine/hierarchical-level-of-detail-in-unreal-engine). Replace groups of distant objects with one merged, simplified proxy mesh and material. | Hierarchical Level of Detail; World Partition HLOD | - | partial | Proxies keep positions and indices only (hlod.rs:138 merge_clusters): no UVs, normals, merged material or texture; partitioned worlds only |
| geo-023 | [Proxy mesh baking](https://dev.epicgames.com/documentation/unreal-engine/proxy-geometry-tool-in-unreal-engine). Combine several meshes into one simplified shell with baked textures for distant viewing. | Proxy Geometry Tool; Merge Actors Simplify | - | partial | No baked proxy textures or materials, no shell remeshing |
| geo-024 | [Baked impostors](https://dev.epicgames.com/documentation/unreal-engine/impostor-baker-plugin-in-unreal-engine). Capture complex objects from several angles and draw them as view-blended cards at long range. | Impostor Baker Plugin | HDRP/SpeedTree billboards | partial | No capture or bake tool, no multi-angle view blending, foliage only |

## Virtualized geometry

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| geo-025 | [Virtualized cluster geometry](https://dev.epicgames.com/documentation/unreal-engine/nanite-virtualized-geometry-in-unreal-engine). Render extremely dense meshes by streaming and drawing only pixel-relevant triangle clusters, without authored LODs. | Nanite | - | missing | No cluster-based virtualized geometry |
| geo-026 | [Virtualized geometry fallback mesh](https://dev.epicgames.com/documentation/unreal-engine/nanite-technical-details). Generate a coarse conventional mesh for platforms and features that cannot use virtualized geometry. | Nanite Fallback Mesh | - | missing | No virtualized geometry, hence no fallback generation |
| geo-027 | [Virtualized skinned meshes](https://dev.epicgames.com/documentation/unreal-engine/working-with-naniteenabled-content). Apply cluster-based virtualized rendering to skeletally animated characters. | Nanite Skeletal Mesh | - | missing | No virtualized skinned meshes |
| geo-028 | [Runtime tessellation and displacement](https://dev.epicgames.com/documentation/unreal-engine/working-with-naniteenabled-content). Subdivide surfaces at render time and offset them by a height map for real silhouette detail. | Nanite Tessellation | HDRP tessellation shaders | partial | Only hand-written offset of existing vertices; no subdivision or height-map displacement; shadows do not replay it |
| geo-029 | [Offline displacement baked into geometry](https://dev.epicgames.com/documentation/unreal-engine/working-with-naniteenabled-content). Apply displacement maps when building the mesh so detail becomes real stored triangles. | Nanite Static Displacement Mapping | - | missing | No build-time displacement into mesh |

## Instancing

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| geo-030 | [GPU instancing](https://docs.unity.com/en-us/engine/6000.0/manual/analysis/graphics-performance-profiling/reduce-draw-calls/gpuinstancing). Draw many copies of one mesh and material in a single draw call with per-instance transforms. | Instanced Static Mesh Component | GPU instancing | present | crates/engine-render-pipeline/src/instancing.rs:67 InstanceBatcher; crates/engine-render-pipeline/src/builtin/mesh/prepare.rs:493 build_batches |
| geo-031 | [Automatic instancing](https://dev.epicgames.com/documentation/unreal-engine/mesh-drawing-pipeline-in-unreal-engine). Merge identical draws into instanced draws without the developer building instance lists. | Mesh Drawing Pipeline dynamic instancing | GPU Resident Drawer | present | crates/engine-render-pipeline/src/builtin/mesh/prepare.rs:493 build_batches groups opaque draws by (mesh, material) |
| geo-032 | [Hierarchical instance culling and LOD](https://dev.epicgames.com/documentation/unreal-engine/instanced-static-mesh-component-in-unreal-engine). Cluster instances spatially so groups are culled and switched in detail efficiently. | Hierarchical Instanced Static Mesh | - | present | crates/engine-world-render/src/foliage/gpu.rs:216 per-cell and per-instance frustum, distance and LOD selection; crates/engine-foliage/src/lod.rs |
| geo-033 | [Per-instance custom data](https://dev.epicgames.com/documentation/unreal-engine/instanced-static-mesh-component-in-unreal-engine). Give each instance its own shader values such as colour without breaking batching. | Per Instance Custom Data | Instanced shader properties | missing | No per-instance shader values; a different tint means a different material and batch |
| geo-034 | [Individual instance editing](https://dev.epicgames.com/documentation/unreal-engine/instanced-static-mesh-component-in-unreal-engine). Select, move and delete single instances of an instanced set in the editor. | ISM instance selection; ISM Editor | - | partial | Brush add and erase only; no selecting or moving a single instance, no editor UI |

## Batching

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| geo-036 | [Dynamic batching of small meshes](https://docs.unity.com/en-us/engine/6000.0/manual/analysis/graphics-performance-profiling/reduce-draw-calls/draw-call-batching). Transform and combine small moving meshes on the CPU each frame into shared draws. | - | Dynamic batching | missing | Small moving meshes and sprites are not transformed into shared draws |
| geo-037 | [Manual mesh combining](https://dev.epicgames.com/documentation/unreal-engine/merging-actors-in-unreal-engine). Merge chosen meshes and optionally their materials into one asset to cut draw calls. | Merge Actors | Mesh combining | partial | No tool to merge chosen meshes into a saved asset with combined materials |

## Scene reuse

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| geo-038 | [Reusable level chunks](https://dev.epicgames.com/documentation/unreal-engine/level-instancing-in-unreal-engine). Author a cluster of objects once and place it repeatedly, keeping all copies linked. | Level Instancing; Packed Level Actor | Prefabs | partial | Instances are not linked to the prefab: no edit propagation or overrides |

## Culling

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| geo-039 | [View frustum culling](https://dev.epicgames.com/documentation/unreal-engine/visibility-and-occlusion-culling-in-unreal-engine). Skip objects whose bounds lie outside the camera view volume. | View Frustum Culling | Camera frustum culling | present | crates/engine-project/src/runtime/render3d.rs:378 and crates/engine-project/src/runtime/cull.rs (on by default in extract_scene_frame) |
| geo-040 | [Per-object distance culling](https://dev.epicgames.com/documentation/unreal-engine/visibility-and-occlusion-culling-in-unreal-engine). Stop drawing objects beyond a set distance, configurable per object or layer. | Distance Culling | Camera layer cull distances | partial | No per-object or per-layer draw distance for ordinary meshes |
| geo-041 | [Size-based cull distance volumes](https://dev.epicgames.com/documentation/unreal-engine/cull-distance-volumes-in-unreal-engine). Define regions where objects are culled at distances chosen by their bounding size. | Cull Distance Volumes | - | missing | No size-based cull distance regions |
| geo-047 | [Scriptable visibility and distance groups](https://docs.unity.com/en-us/engine/6000.0/manual/cameras/occlusion-culling/culling-group-api). Register spheres and get callbacks when they change visibility or distance band. | Significance Manager | CullingGroup API | missing | No visibility or distance-band callbacks |
| geo-048 | [Culling debug views](https://dev.epicgames.com/documentation/unreal-engine/visibility-and-occlusion-culling-in-unreal-engine). Visualise occluded objects, freeze the culling view and read visibility statistics. | Freeze rendering; visualize occluded primitives | Occlusion Culling window visualization | partial | No on-screen occlusion visualisation or freeze-culling-view |

## Occlusion

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| geo-042 | [Baked occlusion visibility data](https://docs.unity.com/en-us/engine/6000.0/manual/cameras/occlusion-culling/occlusion-culling). Precompute which objects are visible from camera cells to skip hidden ones at runtime. | Precomputed Visibility Volumes | Occlusion culling (baked); Occlusion Areas | missing | No baked visibility cells |
| geo-043 | [Hardware occlusion queries](https://dev.epicgames.com/documentation/unreal-engine/visibility-and-occlusion-culling-in-unreal-engine). Ask the GPU whether object bounds are visible and skip those hidden behind others. | Hardware Occlusion Queries | - | partial | No hardware occlusion query path; Hi-Z covers the need |
| geo-044 | [GPU hierarchical depth occlusion culling](https://docs.unity.com/en-us/engine/6000.0/manual/analysis/graphics-performance-profiling/in-urp/gpu-culling). Test objects against a depth pyramid on the GPU to reject occluded geometry each frame. | Hierarchical Z-Buffer Occlusion | GPU occlusion culling | present | crates/engine-render-pipeline/src/pipeline.rs:54 engine.hiz.visibility; crates/engine-render-hiz/src/lib.rs:195; crates/engine-project-core/src/rendering3d/mesh.rs:66 HiZOccluder (opt-in) |
| geo-045 | [Stereo alternate-eye occlusion queries](https://dev.epicgames.com/documentation/unreal-engine/visibility-and-occlusion-culling-in-unreal-engine). Alternate occlusion queries between VR eyes to halve query cost. | Round Robin Occlusion | - | not-applicable | Technique is specific to hardware-query culling |
| geo-046 | [Openable occlusion portals](https://docs.unity.com/en-us/engine/6000.0/manual/cameras/occlusion-culling/class-occlusion-portal). Toggle baked occlusion through doorways as they open and close. | - | Occlusion Portal | missing | No toggleable occlusion portals |

## Spatial data

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| geo-049 | [Mesh distance fields](https://dev.epicgames.com/documentation/unreal-engine/mesh-distance-fields-in-unreal-engine). Precompute signed distance volumes per mesh for soft shadows, ambient occlusion and material effects. | Mesh Distance Fields | SDF Bake Tool (VFX Graph) | missing | No per-mesh signed distance volumes |

## Large worlds

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| geo-050 | [Grid-based world streaming](https://dev.epicgames.com/documentation/unreal-engine/world-partition-in-unreal-engine). Automatically split a large world into cells and load them around players. | World Partition | - | present | crates/engine-mcp/src/tools/streaming.rs:43 streaming_partition; crates/engine-project-world/src/world/streaming/partition/tick.rs:18; crates/engine-streaming/src/scheduler.rs |

## Terrain

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| geo-051 | [Heightfield terrain system](https://docs.unity.com/en-us/engine/6000.0/manual/creating-environments/script-terrain). Large tiled ground surfaces stored as height and weight maps with built-in collision. | Landscape | Terrain | present | crates/engine-terrain/src/heightfield.rs:150; crates/engine-terrain/src/collision.rs; crates/engine-world-render/src/terrain.rs:17 |
| geo-052 | [Continuous terrain LOD](https://dev.epicgames.com/documentation/unreal-engine/landscape-overview). Reduce terrain mesh density with distance without visible cracks between sections. | Landscape geo-mipmap LOD | Terrain pixel error LOD | present | crates/engine-terrain/src/lod.rs:124 LodLayout, :434 morphed_height |
| geo-053 | [Terrain sculpting brushes](https://dev.epicgames.com/documentation/unreal-engine/landscape-sculpt-mode-in-unreal-engine). Raise, lower, smooth and flatten terrain with shaped, falloff-controlled brushes. | Landscape Sculpt Mode | Raise/Lower, Smooth and Set Height tools | partial | Circular brushes via API and MCP only; no editor viewport brush or custom brush shapes |
| geo-054 | [Stamp brushes](https://docs.unity.com/en-us/engine/6000.0/manual/creating-environments/script-terrain/terrain-tools). Press a heightmap shape onto terrain in one click to build landforms. | Landscape Brushes | Stamp Terrain | missing | No heightmap stamp brush |
| geo-055 | [Terrain erosion and advanced sculpt tools](https://docs.unity3d.com/Packages/com.unity.terrain-tools@5.1/manual/index.html). Simulate hydraulic, wind or thermal erosion and use extra sculpting operations on terrain. | Landscape erosion tools | Terrain Tools package | missing | No hydraulic, thermal or wind erosion |
| geo-056 | [Terrain material layer painting](https://dev.epicgames.com/documentation/unreal-engine/landscape-paint-mode-in-unreal-engine). Paint weighted surface layers such as grass, rock and dirt onto terrain. | Landscape Paint Mode; Layer Blend | Terrain Layers; Paint Texture | partial | Max 8 albedo-only layers, no layer normal maps or height blending, no editor viewport painting |
| geo-057 | [Terrain holes](https://docs.unity.com/en-us/engine/6000.0/manual/creating-environments/script-terrain/terrain-tools). Cut openings in terrain for caves and tunnels, affecting rendering and collision. | Landscape Visibility Mask | Paint Holes | present | crates/engine-terrain/src/brush.rs:401 paint_holes; crates/engine-terrain/src/heightfield.rs:572 set_hole; crates/engine-mcp/src/tools/terrain.rs:155 |
| geo-058 | [Heightmap import and export](https://dev.epicgames.com/documentation/unreal-engine/importing-and-exporting-landscape-heightmaps-in-unreal-engine). Exchange terrain elevation data with external world-building tools as image or raw files. | Landscape heightmap import/export | Terrain heightmaps | partial | No PNG or RAW heightmap import or export; programmatic conversion only |
| geo-059 | [Adjacent terrain tiles](https://docs.unity.com/en-us/engine/6000.0/manual/creating-environments/script-terrain/terrain-create-neighbor-terrains). Add neighbouring terrain tiles that connect seamlessly and can be edited together. | Landscape components with World Partition | Create Neighbor Terrains | partial | No seam stitching, shared LOD or cross-tile editing |
| geo-060 | [Non-destructive terrain edit layers](https://dev.epicgames.com/documentation/unreal-engine/landscape-edit-layers-in-unreal-engine). Stack reorderable height and paint layers that can be hidden, locked or weighted. | Landscape Edit Layers | - | missing | No non-destructive sculpt or paint layer stack |
| geo-061 | [Scripted procedural terrain brushes](https://dev.epicgames.com/documentation/unreal-engine/landscape-blueprint-brushes-in-unreal-engine). Custom brushes driven by scripts that regenerate terrain shape and materials procedurally. | Landscape Blueprint Brushes | Custom terrain tools | missing | No scripted or plug-in procedural brushes |
| geo-062 | [Runtime terrain modification](https://docs.unity.com/en-us/engine/6000.0/manual/creating-environments/script-terrain/terrain-runtime). Change terrain heights and layers from game code during play. | - | Terrain runtime API (TerrainData) | present | crates/engine-project-world/src/world/terrain/service/api.rs:54 sculpt, :75 paint_layer, :100 paint_holes |
| geo-063 | [Virtualized terrain geometry](https://dev.epicgames.com/documentation/unreal-engine/using-nanite-with-landscapes-in-unreal-engine). Render terrain through the virtualized geometry system for higher density and throughput. | Nanite Landscape | - | missing | No virtualized terrain path |
| geo-064 | [Mesh-based non-heightfield terrain](https://dev.epicgames.com/documentation/unreal-engine/mesh-terrain-in-unreal-engine). Build terrain from meshes so overhangs and arbitrary shapes are possible at large scale. | Mesh Terrain | - | missing | No mesh-based terrain system; only static meshes with trimesh colliders |
| geo-065 | [Cached runtime terrain texturing](https://dev.epicgames.com/documentation/unreal-engine/runtime-virtual-texturing-in-unreal-engine). Render layered ground materials into a virtual texture reused by terrain and blended objects. | Runtime Virtual Texturing | - | missing | No runtime virtual texturing or terrain-object blending |
| geo-066 | [Integrated water bodies](https://dev.epicgames.com/documentation/unreal-engine/water-system-in-unreal-engine). Spline-authored rivers, lakes and oceans that carve terrain and support buoyancy. | Water System | HDRP Water System | partial | Water does not carve terrain (shore attenuation only) |

## Foliage

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| geo-067 | [Foliage and tree painting](https://dev.epicgames.com/documentation/unreal-engine/foliage-mode-in-unreal-engine). Scatter many plant or prop instances over surfaces with a density brush and erase tool. | Foliage Mode | Terrain Paint Trees and Details | partial | No editor viewport paint tool; paints on terrain or PCG surfaces only, not arbitrary meshes |
| geo-068 | [Scatter placement filters and variation](https://dev.epicgames.com/documentation/unreal-engine/foliage-mode-in-unreal-engine). Constrain painted instances by density, slope, height and surface type with random scale and rotation. | Foliage Types and filters | Tree and detail brush settings | present | crates/engine-foliage/src/scatter.rs:605 scatter; crates/engine-foliage/src/types.rs:124 DensityMap (slope, height, layer, scale, yaw) |
| geo-069 | [Material-driven grass spawning](https://dev.epicgames.com/documentation/unreal-engine/grass-quick-start-in-unreal-engine). Automatically cover terrain with grass meshes wherever chosen surface layers are painted. | Landscape Grass Type | Terrain grass and detail layers | present | crates/engine-foliage/src/types.rs:124 DensityMap::Layer; crates/engine-foliage/src/scatter.rs:631; engine.Foliage terrain target regenerates on edits |
| geo-070 | [Camera-facing grass cards](https://docs.unity.com/en-us/engine/6000.0/manual/creating-environments/script-terrain/terrain-grass). Render textured grass quads as lightweight terrain details that can face the camera. | - | Grass Texture details | present | crates/engine-foliage/src/types.rs:28 Impostor card with impostor_distance; crates/engine-world-render/src/foliage/foliage.wgsl:119 vs_billboard |
| geo-071 | [Simulated procedural forest seeding](https://dev.epicgames.com/documentation/unreal-engine/procedural-foliage-tool-in-unreal-engine). Grow plant distributions by simulating seed spreading, shade tolerance and species competition. | Procedural Foliage Tool | - | missing | No ecological growth simulation |
| geo-073 | [Wind animation for vegetation](https://docs.unity.com/en-us/engine/6000.0/manual/creating-environments/script-terrain/terrain-trees/wind-zones/class-wind-zone). Drive swaying of trees and grass from global or local wind sources. | Wind Directional Source; Dynamic Wind | Wind Zone | partial | One wind per foliage component; no local wind sources or shared global wind; CPU fallback does not sway |
| geo-074 | [Specialised tree asset import](https://docs.unity.com/en-us/engine/6000.0/manual/creating-environments/script-terrain/terrain-trees/speed-tree). Import third-party or authored tree models with wind data and staged detail levels. | SpeedTree import | SpeedTree import; Tree Editor | missing | No tree-format import with wind data |
| geo-075 | [Baked vertex animation for plants](https://dev.epicgames.com/documentation/unreal-engine/pivot-painter-tool-in-unreal-engine). Encode pivot and rotation data so shaders animate many branches cheaply. | Pivot Painter Tool | - | missing | No baked pivot/rotation vertex animation |
| geo-076 | [Virtualized dense foliage](https://dev.epicgames.com/documentation/unreal-engine/nanite-foliage). Render massive detailed vegetation using assembled instances and voxel representations at distance. | Nanite Foliage | - | missing | No virtualized or voxelised foliage |
| geo-077 | [Strand-based hair and fur](https://dev.epicgames.com/documentation/unreal-engine/hair-rendering-and-simulation-in-unreal-engine). Render and simulate individual hair strands with card and mesh fallbacks at lower detail. | Groom | - | missing | No hair strands, cards or simulation |

## Procedural placement

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| geo-072 | [Node-graph procedural content generation](https://dev.epicgames.com/documentation/unreal-engine/procedural-content-generation-framework-in-unreal-engine). Rule graphs that scatter and assemble world content from terrain, splines and volumes, in editor or runtime. | Procedural Content Generation Framework | - | partial | No spline inputs; surface changes need a manual regenerate bump |

## Splines

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| geo-078 | [General spline paths](https://docs.unity3d.com/Packages/com.unity.splines@2.8/manual/index.html). Edit curves in the scene and sample position and tangent from code. | Blueprint Spline Component | Splines package | missing | No general spline component, editor or sampling API |
| geo-079 | [Mesh deformation along splines](https://dev.epicgames.com/documentation/unreal-engine/blueprint-splines-in-unreal-engine). Bend and repeat meshes along a curve to make pipes, rails and roads. | Spline Mesh Component | Splines extrude and instantiate | missing | No mesh deformation along splines |
| geo-080 | [Terrain-conforming road splines](https://dev.epicgames.com/documentation/unreal-engine/landscape-splines-in-unreal-engine). Draw roads that flatten and paint the terrain and lay meshes along the route. | Landscape Splines | - | missing | No road spline tool |
| geo-081 | [Physically simulated cables](https://dev.epicgames.com/documentation/unreal-engine/cable-components-in-unreal-engine). Render hanging ropes or wires that sag and swing between attachment points. | Cable Components | - | partial | No cable component with sag simulation and tube or ribbon rendering between two points |

## Lines

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| geo-082 | [Line rendering](https://docs.unity.com/en-us/engine/6000.0/manual/visual-effects/lines-trails-billboards/rendering-lines). Draw camera-facing ribbons of chosen width and colour through a list of points. | - | Line Renderer | missing | No game-facing line or ribbon renderer |
| geo-083 | [Motion trails](https://docs.unity.com/en-us/engine/6000.0/manual/visual-effects/lines-trails-billboards/rendering-trails). Leave a fading ribbon behind a moving object. | Niagara ribbon renderer | Trail Renderer | missing | No motion trails |

## Decals

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| geo-084 | [Projected deferred decals](https://dev.epicgames.com/documentation/unreal-engine/decal-materials-in-unreal-engine). Project material detail such as colour, normal and roughness onto surfaces within a volume. | Decal Actor; DBuffer Decals | URP Decal Projector; HDRP Decal Projector | partial | Authored decals are a camera list (max 64), not entities, without colour or normal textures (native API only) |
| geo-085 | [Mesh decals](https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.0/manual/decals.html). Apply decal materials on placed geometry to add surface detail without projection volumes. | Mesh Decals | Decal meshes | partial | No decal material mode: no depth bias or normal/roughness blending into the surface below |
| geo-086 | [Decal receiver filtering](https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.0/manual/decals.html). Choose which objects accept which decals. | Receives Decals; Decal Response | Decal Layers | missing | All opaque surfaces inside the box receive the decal |
| geo-087 | [Decal draw ordering](https://dev.epicgames.com/documentation/unreal-engine/decal-materials-in-unreal-engine). Set priority so overlapping decals layer predictably. | Decal Sort Order | Decal draw order priority | present | crates/engine-render-pipeline/src/decals/mod.rs:89; decals applied in authored list order |
| geo-088 | [Decal distance and size fading](https://dev.epicgames.com/documentation/unreal-engine/decal-actors-in-unreal-engine). Fade decals out when distant or small on screen to save cost. | Decal Fade Screen Size | Decal Projector draw distance and fade | missing | No distance or screen-size fading |

## 2D sprites

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| geo-089 | [Sprite rendering](https://docs.unity.com/en-us/engine/6000.0/manual/unity2d/sprite/sprite-renderer-reference). Draw textured 2D images as game objects with tint and flipping. | Paper 2D sprites | Sprite Renderer | present | crates/engine-project-core/src/schema/components/sprite.rs:33 SpriteRenderer tint; crates/engine-project/src/runtime/render.rs:237; flip via negative scale (crates/engine-project-core/src/transforms.rs:45 rejects only near-zero) |
| geo-090 | [Sprite sheet slicing](https://docs.unity.com/en-us/engine/6000.0/manual/unity2d/sprite). Cut many sprites from one texture, automatically or on a grid, and set pivots. | Paper 2D sprite extraction | Sprite Editor | partial | Rectangles typed by hand; no grid or automatic slicing or named sprite assets |
| geo-091 | [Sprite atlas packing](https://docs.unity.com/en-us/engine/6000.0/manual/unity2d/sprite/atlas). Pack sprites into shared textures, with resolution variants and on-demand loading. | Paper 2D sprite atlas groups | Sprite Atlas | missing | No sprite atlas packing, variants or on-demand loading |
| geo-092 | [Nine-slice and tiled scaling](https://docs.unity.com/en-us/engine/6000.0/manual/unity2d/sprite/9-slice). Resize or tile a sprite while keeping its corners and borders undistorted. | - | 9-slicing; Sprite Renderer draw modes | partial | World sprites have no nine-slice or tiled draw mode |
| geo-093 | [Tight sprite outline meshes](https://docs.unity.com/en-us/engine/6000.0/manual/unity2d/sprite/generate-outline). Crop transparent area with a polygon outline to reduce overdraw. | Sprite render geometry editing | Custom Outline | missing | No tight outline meshes |
| geo-094 | [Sprite collision shape generation](https://docs.unity.com/en-us/engine/6000.0/manual/unity2d/sprite/create-collision-geometry). Generate or hand-edit collision outlines from sprite artwork. | Sprite collision geometry | Custom Physics Shape | partial | No generation from sprite alpha and no visual outline editor |
| geo-095 | [2D draw order sorting](https://docs.unity.com/en-us/engine/6000.0/manual/unity2d/sprite/sort-sprites). Control overlap using sorting layers, order values, axis sorting and grouped objects. | Translucency sort priority | Sorting Layers; Sorting Group | partial | Integer layer only: no Y/axis sorting, order-within-layer field or grouped sorting |
| geo-096 | [Sprite masking](https://docs.unity.com/en-us/engine/6000.0/manual/unity2d/sprite/mask). Hide or reveal parts of sprites using a mask shape. | - | Sprite Mask | missing | No sprite masking |
| geo-097 | [Frame-by-frame sprite animation](https://dev.epicgames.com/documentation/unreal-engine/paper-2d-flipbooks-in-unreal-engine). Play a sequence of sprites at set frame durations. | Paper 2D Flipbooks | Sprite animation clips | present | crates/engine-project-core/src/content/geometry.rs:70 animation_frame; crates/engine-project-core/src/schema/components/sprite.rs:39-42 frames/framesPerSecond; SpriteFrame override crates/engine-project-core/src/runtime/resources.rs:95 |
| geo-098 | [Skeletal 2D character animation](https://docs.unity3d.com/Packages/com.unity.2d.animation@10.0/manual/index.html). Rig sprites with bones and weights and animate or swap parts. | - | 2D Animation package | partial | No 2D bones, weighted sprite deformation, rig editor or part swapping |
| geo-099 | [Layered art file import](https://docs.unity3d.com/Packages/com.unity.2d.psdimporter@10.0/manual/index.html). Import layered image files as separate, positioned sprites that keep the original arrangement. | - | 2D PSD Importer | missing | No layered image import |
| geo-100 | [Spline-shaped 2D terrain](https://docs.unity3d.com/Packages/com.unity.2d.spriteshape@10.0/manual/index.html). Draw freeform closed or open shapes whose edge and fill sprites follow a curve. | - | 2D SpriteShape | missing | No spline-shaped 2D terrain |
| geo-101 | [Pixel-perfect camera](https://docs.unity.com/en-us/engine/6000.0/manual/unity2d/2d-urp/2d-pixelperfect). Keep pixel art crisp and stable when scaling, moving and rotating. | - | Pixel Perfect Camera | present | crates/engine-desktop/src/camera.rs:124; crates/engine-project-core/src/schema/components/camera_2d.rs:35 pixel_snap; crates/engine-project-core/src/runtime/frame.rs:48 |
| geo-102 | [Sprite secondary maps](https://docs.unity3d.com/Packages/com.unity.2d.psdimporter@10.0/manual/index.html). Attach normal or mask textures to sprites so 2D lighting and shaders can use them. | Sprite additional source textures | Secondary Textures | present | crates/engine-project-core/src/lighting2d.rs:88 SpriteLighting2D; crates/engine-project/src/runtime/render3d/lit2d.rs:98 normal and metallic-roughness maps |

## Tilemaps

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| geo-103 | [Grid tilemaps with layers](https://docs.unity.com/en-us/engine/6000.0/manual/unity2d/tilemaps/tilemaps). Paint levels from tile palettes onto layered 2D grids. | Paper 2D Tile Sets and Tile Maps | Tilemap; Tile Palette | partial | No visual tile-palette painting in the editor (data, API and MCP only) |
| geo-104 | [Isometric tilemaps](https://docs.unity.com/en-us/engine/6000.0/manual/unity2d/tilemaps/isometric-tilemap). Lay tiles on a diamond grid with correct depth ordering and optional heights. | Paper 2D isometric projection | Isometric Tilemap | missing | No isometric grids |
| geo-105 | [Hexagonal tilemaps](https://docs.unity.com/en-us/engine/6000.0/manual/unity2d/tilemaps/hexagonal-tilemap). Lay out tiles on point-top or flat-top hexagonal grids. | Paper 2D hexagonal projection | Hexagonal Tilemap | missing | No hexagonal grids |
| geo-106 | [Rule, animated and scripted tiles](https://docs.unity3d.com/Packages/com.unity.2d.tilemap.extras@4.1/manual/index.html). Tiles that pick sprites from neighbour rules, animate, or run custom logic. | - | Scriptable Tiles; 2D Tilemap Extras | partial | Rule tiles only; no animated or custom-logic tiles |
| geo-107 | [Custom tile painting brushes](https://docs.unity.com/en-us/engine/6000.0/manual/unity2d/tilemaps/custom-tiles-brushes). Brushes that paint lines, random sets, groups or game objects onto grids. | - | Scriptable Brushes | partial | Set, rect and flood only; no line, random, group or object brushes |
| geo-108 | [Automatic tilemap collision](https://docs.unity.com/en-us/engine/6000.0/manual/unity2d/tilemaps/tilemap-collider-2d). Generate and merge collision shapes from the painted tiles. | Tile Set per-tile collision | Tilemap Collider 2D | present | crates/engine-tilemap/src/collision.rs:29 merge_cells; crates/engine-project-world/src/world/tilemap/service.rs:461 |

## Added in review

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| geo-109 | [Morph targets / blend shapes](https://docs.unity3d.com/Manual/BlendShapes.html). Deform mesh vertices by weighted stored shapes, for faces and corrective shapes. The engine appears to have this (docs/animation-morph.md, crates/engine-assets/src/import.rs:169), unless another area of the catalogue already covers it. | Morph Targets | Blend Shapes | present | crates/engine-assets/src/import/geometry.rs:247; crates/engine-project-sim/src/simulation/morph.rs; crates/engine-project-core/src/simulation/types.rs:252 MorphWeights, :265 MorphPlayer |
| geo-110 | [Mesh sockets](https://dev.epicgames.com/documentation/en-us/unreal-engine/skeletal-mesh-sockets-in-unreal-engine). Named attach points authored on a mesh or skeleton for placing other objects. | Skeletal and Static Mesh Sockets | - | partial | No named socket definition with offset on a mesh or skeleton, no socket lookup or script attach helper, no editor socket preview. Attaching means parenting to an imported node entity by ID. |
| geo-111 | [Static mesh collision generation](https://dev.epicgames.com/documentation/en-us/unreal-engine/setting-up-collisions-with-static-meshes-in-unreal-engine). Author or auto-generate simple and convex collision shapes for an imported mesh. | Static Mesh collision; Auto Convex Collision | Mesh Collider (convex) | partial | No generation of simple or convex collision from an imported mesh, no convex decomposition, no editor authoring. The hull code in engine-destruction/src/hull.rs:74 is private to fracture. |
| geo-112 | [Normal and tangent generation on import](https://docs.unity3d.com/Manual/FBXImporter-Model.html). Import or recompute vertex normals and tangents, with smoothing controls. | Static Mesh build settings | Model import Normals and Tangents | missing | Import-time normal and tangent generation or recompute, and smoothing controls |
| geo-113 | [Vertex-cached geometry playback](https://dev.epicgames.com/documentation/en-us/unreal-engine/alembic-file-importer-in-unreal-engine). Import and play per-frame baked mesh animation from Alembic caches. | Geometry Cache; Alembic File Importer | Alembic package | missing | Alembic or baked per-frame mesh cache import and playback |
| geo-114 | [Programmable GPU mesh deformers](https://dev.epicgames.com/documentation/unreal-engine/deformer-graph-in-unreal-engine). User-authored compute graphs that deform skinned or static mesh vertices. | Deformer Graph | - | partial | No user-authored compute deformer graph and no hook to chain custom deformation onto skinning. Shader displacement is not replayed in the shadow pass. |
| geo-115 | [Global LOD bias and maximum LOD level](https://docs.unity.com/en-us/engine/6000.5/script-reference/unityengine/qualitysettings/maximumlodlevel). Quality settings that shift LOD switch distances or force coarser levels across all meshes. | Static mesh LOD distance scale scalability settings | QualitySettings.lodBias and maximumLODLevel | partial | No global LOD bias or maximum LOD level across meshes. |
| geo-116 | [Game-code GPU-driven indirect mesh drawing](https://docs.unity3d.com/ScriptReference/Graphics.RenderMeshIndirect.html). Draw large instance sets from GPU buffers with indirect arguments filled by compute or game code. | - | Graphics.RenderMeshIndirect | partial | No engine API for drawing a mesh instanced with indirect arguments from game buffers. A game has to write its own wgpu render feature and pipeline; HiZIndirect is a visibility-culling adapter capped at 65536 instances |
| geo-117 | [Tree and foliage collision](https://docs.unity3d.com/6000.2/Documentation/Manual/terrain-Tree-Colliders.html). Painted trees and plants get collision shapes that characters and physics hit. | Foliage instance collision | Terrain tree colliders | missing | Collision shapes per foliage type or instance that physics and character controllers hit |
| geo-118 | [Interactive foliage bending](https://dev.epicgames.com/documentation/en-us/unreal-engine/python-api/class/InteractiveFoliageActor?application_version=5.0). Plants bend away from characters or objects that touch them. | Interactive Foliage Actor | - | missing | No character or object interaction input to foliage bending. |
| geo-119 | [Toggleable world content layers](https://dev.epicgames.com/documentation/unreal-engine/world-partition-data-layers-in-unreal-engine). Group placed objects into layers that are loaded or unloaded together in editor and at runtime. | World Partition Data Layers | Multi-scene editing (additive scenes) | partial | Layers only work for partitioned streaming cells. engine.DataLayer has no effect on ordinary scenes (docs/streaming.md:98), and the editor has no layer panel or toggle. |

## Only in Farwake

Capabilities found in the source that the lists above do not name.

| Feature | Evidence |
| --- | --- |
| Morph targets / blend shapes. glTF morph targets imported and played back with authored weights | crates/engine-project-core/src/simulation/types.rs:265 MorphPlayer; crates/engine-project-sim/src/simulation/morph.rs; crates/engine-assets/src/import/geometry.rs:247 |
| Mesh fracture. 2D polygon and 3D mesh pre-fracture for destructibles | crates/engine-destruction/src/fracture.rs:97 fracture; crates/engine-destruction/src/fracture2d.rs:250 fracture_polygon |
| Automatic lightmap UVs and lightmap baker. UV2 unwrap plus offline lightmap bake with per-instance atlas regions | crates/engine-tooling/src/lightmap/unwrap.rs:112; crates/engine-lightmap/src/bake.rs:157 |
| Terrain navmesh baking. Navigation input and navmesh generated from the heightfield, honouring holes and slope | crates/engine-terrain/src/navigation.rs:63 navigation_soup; crates/engine-mcp/src/tools/terrain.rs:187 terrain_navmesh |
| Origin-rebasing large worlds for scattered content. Foliage and world content stay stable across floating-origin shifts | crates/engine-project-world/src/world/coordinates/service.rs; crates/engine-foliage/src/scatter.rs:605 (absolute-cell scatter) |
| AI/MCP world authoring tools. Headless, bounded tools for terrain, foliage, tilemap, PCG and partition authoring | crates/engine-mcp/src/tools/terrain.rs:33; crates/engine-mcp/src/tools/foliage.rs; crates/engine-mcp/src/tools/tilemap.rs; crates/engine-mcp/src/tools/streaming.rs:43 |
| GPU foliage and terrain shadows and terrain motion vectors. Instanced, camera-independent shadow casting for vegetation and terrain | crates/engine-world-render/src/terrain.rs:13-18; crates/engine-world-render/src/foliage.rs:161 |
