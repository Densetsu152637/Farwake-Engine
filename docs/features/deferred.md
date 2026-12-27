# Deferred feature gaps

Gaps that the [gap plan](../plans/feature-gaps/plan.md) leaves out, with the reason. Everything else that is partial or missing is planned there.

| ID | Feature | Value | Reason |
| --- | --- | --- | --- |
| geo-018 | Automatic LOD generation | high | Already planned: performance node mesh-levels (generate mesh detail levels at import). |
| geo-016 | Asynchronous mesh upload | medium | Already planned: optimisation-0.12 node gpu-meshes (range upload and residency from cooked payloads). |
| geo-020 | Skeletal mesh LOD with bone reduction | medium | Partly planned in optimisation-0.12 node boss-lod (in review, per-region skinned LOD). Data-driven levels and bone reduction should follow boss-lod and mesh-levels, which both change the same data. |
| geo-015 | On-disk mesh compression | medium | The cooked mesh payload format belongs to asset-pack (in review) and gpu-meshes (pending); add compression after both land. |
| geo-064 | Mesh-based non-heightfield terrain | medium | Huge: a volumetric or mesh terrain system needs its own design for representation, meshing, LOD, collision, navigation and editing. Static meshes with trimesh colliders cover overhangs meanwhile. |
| geo-098 | Skeletal 2D character animation | medium | Huge: 2D bones, weighted sprite deformation, a rig editor and part swapping need their own multi-PR plan, after geo-sprite-assets provides layered import. |
| geo-004 | Mesh export round trip | low | Low value: mesh export round trip. |
| geo-007 | Scripted geometry operations library | low | Low value, large mesh-editing and modelling tools (geo-007, 009, 010, 011, 012) suit external content tools. |
| geo-009 | Polygon-level mesh editing | low | Low value, huge polygon editing. |
| geo-010 | UV editing | low | Low value UV editing. |
| geo-011 | Mesh sculpting and vertex painting | low | Low value sculpting and vertex painting. |
| geo-012 | Lattice deformation | low | Low value lattice deformation. |
| geo-014 | Vertex attribute compression | low | Low value vertex compression. |
| geo-019 | Shared LOD settings presets | low | Low value shared LOD presets. |
| geo-025 | Virtualized cluster geometry | low | Low value, huge virtualized geometry. |
| geo-026 | Virtualized geometry fallback mesh | none | No value without virtualized geometry. |
| geo-027 | Virtualized skinned meshes | low | Low value, huge virtualized skinned meshes. |
| geo-028 | Runtime tessellation and displacement | low | Low value tessellation and displacement. |
| geo-029 | Offline displacement baked into geometry | low | Low value offline displacement. |
| geo-037 | Manual mesh combining | low | Low value manual mesh combining. |
| geo-041 | Size-based cull distance volumes | low | Low value cull distance volumes. |
| geo-042 | Baked occlusion visibility data | low | Low value baked occlusion; Hi-Z covers the need. |
| geo-043 | Hardware occlusion queries | none | No value; Hi-Z covers hardware occlusion queries. |
| geo-046 | Openable occlusion portals | low | Low value occlusion portals. |
| geo-049 | Mesh distance fields | low | Low value mesh distance fields. |
| geo-061 | Scripted procedural terrain brushes | low | Low value scripted terrain brushes. |
| geo-063 | Virtualized terrain geometry | low | Low value, huge virtualized terrain. |
| geo-065 | Cached runtime terrain texturing | low | Low value cached runtime terrain texturing. |
| geo-071 | Simulated procedural forest seeding | low | Low value simulated forest seeding. |
| geo-074 | Specialised tree asset import | low | Low value specialised tree import. |
| geo-075 | Baked vertex animation for plants | low | Low value baked vertex animation. |
| geo-076 | Virtualized dense foliage | low | Low value, huge virtualized foliage. |
| geo-077 | Strand-based hair and fur | low | Low value, huge strand hair. |
| geo-085 | Mesh decals | low | Low value mesh decals. |
| geo-093 | Tight sprite outline meshes | low | Low value tight sprite meshes. |
| geo-113 | Vertex-cached geometry playback | low | Low value, large geometry cache playback. |
| geo-114 | Programmable GPU mesh deformers | low | Low value, large compute deformer graph. |
| lit-004 | Pyramid and box projector lights | low | Low value: extra light shapes and IES profiles; revisit after lit-light-properties. |
| lit-006 | Tube and disc area lights | low | Low value: extra light shapes and IES profiles; revisit after lit-light-properties. |
| lit-009 | IES photometric profiles | low | Low value: extra light shapes and IES profiles; revisit after lit-light-properties. |
| lit-015 | Many shadowed dynamic lights | low | Low value, huge renderer subsystem. |
| lit-024 | Virtual shadow maps | low | Low value, huge renderer subsystem. |
| lit-032 | Distance field shadows | low | Low value, huge distance-field subsystem. |
| lit-037 | Distance field ambient occlusion | low | Low value, huge distance-field subsystem. |
| lit-042 | Surface lighting cache | low | Low value, huge GI subsystem. |
| lit-043 | Far-field GI tracing | low | Low value, huge GI subsystem. |
| lit-046 | Enlighten real-time lightmap GI | low | Low value, huge GI subsystem. |
| lit-027 | Selectable shadow filtering quality | low | Low value shadow refinement. |
| lit-030 | Micro shadows | low | Low value shadow refinement. |
| lit-031 | Screen-space shadow resolve | low | Low value shadow refinement. |
| lit-033 | Capsule shadows | low | Low value shadow refinement. |
| lit-034 | Far-distance shadow cascades | low | Low value shadow refinement. |
| lit-079 | Coloured shadows through transparency | low | Low value ray tracing refinement. |
| lit-080 | Ray-traced contact shadows | low | Low value ray tracing refinement. |
| lit-081 | Recursive ray-traced materials | low | Low value ray tracing refinement. |
| lit-082 | Ray-traced subsurface scattering | low | Low value ray tracing refinement. |
| lit-084 | Ray tracing geometry cost controls | low | Low value ray tracing refinement. |
| lit-047 | Indirect lighting intensity controls | low | Low value indirect lighting control. |
| lit-051 | Distributed lighting builds | low | Low value baking workflow extra. |
| lit-058 | Light portals | low | Low value baking workflow extra. |
| lit-059 | Switchable baked lighting scenarios | low | Low value baking workflow extra. |
| lit-062 | Local probe density control | low | Low value probe extra; needs lit-probe-volume first. |
| lit-064 | Probe data streaming | low | Low value probe extra; needs lit-probe-volume first. |
| lit-066 | Per-object probe volume | low | Low value probe extra; needs lit-probe-volume first. |
| lit-071 | Recursive probe reflections | low | Low value probe extra; needs lit-probe-capture first. |
| lit-119 | Runtime light probe authoring API | low | Low value runtime probe authoring API; needs lit-probe-capture first. |
| lit-085 | Progressive path tracer | low | Low value path tracer integration; game-camera tracing is already planned in path-tracing node camera. |
| lit-086 | Path-traced output denoising | low | Low value path tracer integration; revisit after path-tracing node camera. |
| lit-087 | Offline path-traced render passes | low | Low value path tracer integration; revisit after path-tracing node camera. |
| lit-093 | Planet-scale views | low | Low value planet-scale views. |
| lit-103 | Authorable cloud shapes | low | Low value cloud authoring. |
| lit-108 | Shader-driven volume density | low | Low value fog volume shading. |
| lit-111 | Animated volume data playback | low | Low value volume data playback. |
| lit-115 | Caustics | low | Low value: caustics project reachability and water/glass caustics. |
| mat-071 | Block-compressed GPU formats | high | BC7/BC5 with RGBA8 fallback is already planned in performance node block-textures; ASTC and ETC need mobile hardware nobody here has. |
| mat-073 | Mipmap generation options | high | Mip chains are already planned in performance node block-textures. Filter choice and alpha coverage preservation should be added to that node's acceptance rather than planned twice. |
| mat-084 | Procedural texture graph baking | low | Low value, large: a texture node graph editor and baker suit external content tools. |
| mat-086 | Mipmap streaming with memory budget | medium | Already planned: optimisation-0.12 nodes texture-residency (in review) and gpu-textures (default range uploads, releases CPU payloads). |
| mat-089 | Asynchronous texture upload | medium | Already planned: optimisation-0.12 nodes gpu-textures and transfer-window (pooled worker reads, bounded asynchronous transfers). |
| mat-003, mat-004, mat-009, mat-010, mat-011, mat-014, mat-015, mat-016, mat-017, mat-018, mat-021 | - | - | Low value: extra shading models and lobes; none comes free with a planned node. |
| mat-006, mat-025, mat-030, mat-033, mat-040 | - | - | Low value: deeper subsurface, translucency, tessellation, bent normal and volume material features. |
| mat-020, mat-063 | - | - | Low value and large or huge layered material frameworks. |
| mat-023, mat-052, mat-055, mat-057, mat-065, mat-067 | - | - | Low value material authoring controls; alpha-to-coverage would also need MSAA. |
| mat-070, mat-076, mat-077, mat-079, mat-080, mat-087, mat-088, mat-094 | - | - | Low value texture authoring, array, volume and streaming controls. |
| mat-081, mat-090, mat-091, mat-092, mat-093, mat-095 | - | - | Low value and large or huge virtual and sparse texturing; sparse resources are also blocked by wgpu. |
| mat-100, mat-103, mat-104, mat-107, mat-111 | - | - | Low value renderer infrastructure and shader tooling; async compute is blocked by wgpu's single queue. |
| mat-119 | Custom ray tracing shaders and per-path material switches | low | Low value and blocked by wgpu 30: no any-hit or ray tracing pipelines. |
| mat-121 | Geometry and mesh shader stages | low | Low value and large: mesh, task, geometry and tessellation stages for authored shaders, partly unsupported by wgpu. |
| ren-042 | Dynamic resolution | high | Already planned elsewhere: performance plan node 'resolution' (4K preset and dynamic resolution). |
| ren-012 | Render graph | medium | docs/rendering-architecture.md records a full render graph as rejected until transient memory matters; reopening needs an owner decision. Resource listing for inspection is covered by ren-debug-views. |
| ren-109 | Low-latency mode (Reflex class) | low | Already planned and owner-deferred: engine-roadmap node 'dlss-reflex', blocked by a missing wgpu hook. |
| ren-004 | Mobile forward renderer | low | Low or no value and no mobile host exists. |
| ren-005 | Mobile deferred renderer | none | Low or no value and no mobile host exists. |
| ren-006 | Desktop renderer on high-end mobile | none | Low or no value and no mobile host exists. |
| ren-007 | Framebuffer fetch and subpass reads | none | Low value, mobile tile path, limited by wgpu. |
| ren-008 | On-tile post-processing | none | Low value, mobile tile path, limited by wgpu. |
| ren-062 | Low-cost mobile depth of field | none | No value without a mobile host. |
| ren-001 | Deferred shading path | low | Low value and a large alternative render path. |
| ren-010 | Author a custom render pipeline | low | Low value, large pipeline architecture change. |
| ren-013 | Transient resource aliasing | low | Low value, needs the rejected render graph. |
| ren-014 | Async compute passes | low | Low value, wgpu exposes no separate compute queue. |
| ren-015 | Automatic pass merging | none | Low value, wgpu has no subpass merging. |
| ren-019 | Volume-scoped custom passes | low | Low value pipeline extension. |
| ren-028 | Subpixel morphological anti-aliasing | low | Low value extra anti-aliasing option. |
| ren-037 | Intel XeSS upscaling | low | Low value vendor SDK integration. |
| ren-043 | Variable rate shading | low | Low value, variable rate shading limited by wgpu. |
| ren-047 | HDR and gamut debug views | low | Low value HDR debug view; can follow ren-debug-views. |
| ren-049 | OpenColorIO colour management | low | Low value, large colour management. |
| ren-051 | Shadows, midtones and highlights grading | low | Low value grading or lens option. |
| ren-054 | Colour curves, mixer and split toning | low | Low value grading or lens option. |
| ren-057 | Local exposure | low | Low value grading or lens option. |
| ren-059 | Convolution bloom | none | Low value grading or lens option. |
| ren-060 | Lens dirt mask | low | Low value grading or lens option. |
| ren-070 | Panini projection | low | Low value grading or lens option. |
| ren-071 | Alpha preservation through post | low | Low value compositing feature. |
| ren-073 | Physical camera model | low | Low value camera model option. |
| ren-074 | Lens shift and gate fit | low | Low value camera model option. |
| ren-081 | Camera-relative rendering | low | Low value; floating-origin rebasing is the recorded choice. |
| ren-084 | Cube map scene capture | low | Low value capture; can build on ren-camera-views later. |
| ren-086 | Multiple monitor output | low | Low value specialised display output. |
| ren-087 | Synchronised cluster rendering | none | No value, huge and needs cluster hardware. |
| ren-088 | Warped projection surface output | none | No value specialised projection output. |
| ren-089 | Single-pass stereo rendering | low | Low value XR performance work needing multiview and headset hardware. |
| ren-090 | Fixed foveated rendering | low | Low value XR work needing headset hardware. |
| ren-091 | Eye-tracked foveated rendering | none | No value, needs eye-tracking hardware. |
| ren-093 | Path tracing denoiser | low | Low value offline rendering. |
| ren-094 | Accumulated sub-frame rendering | low | Low value offline rendering. |
| ren-095 | Batch cinematic render queue | low | Low value offline rendering. |
| ren-096 | Node-graph render configuration | none | No value offline rendering. |
| ren-097 | Render passes and arbitrary outputs | low | Low value offline rendering. |
| ren-098 | Tiled high-resolution rendering | low | Low value offline rendering. |
| ren-099 | Panoramic rendering | low | Low value offline rendering. |
| ren-104 | Real-time compositing | low | Low value compositing feature. |
| ren-105 | Remote video streaming of rendered frames | low | Low value, large streaming and remote input service. |
| vfx-082 | Water caustics | medium | Already planned: optimisation-0.12 node caustics (in review). |
| vfx-105 | Effect instancing | medium | Already planned: optimisation-0.12 node vfx-budget (in review) batches emitter work. The 16-emitter cap is handled by pooling in vfx-effect-instances. |
| vfx-067 | Real-time 2D gas simulation | medium | Huge: a real-time gas solver and its renderer are a separate subsystem. |
| vfx-068 | Real-time 3D gas, fire and explosion simulation | medium | Huge: 3D gas, fire and explosion simulation with volume rendering. |
| vfx-072 | Volume rendering of smoke and fire assets | medium | Huge: placed smoke and fire volume playback needs a volume asset pipeline (vfx-071, low value) that does not exist. |
| vfx-014 | Point cache emission | low | Low value: niche emission source. |
| vfx-015 | Scene depth buffer emission | low | Low value: niche emission source. |
| vfx-016 | Grid and sequential emission | low | Low value: ordered emission. |
| vfx-021 | Vector field forces | low | Low value: advanced force or constraint. |
| vfx-022 | Attraction to signed distance field shapes | low | Low value: advanced force or constraint. |
| vfx-025 | Particle distance and pendulum constraints | low | Low value: advanced force or constraint. |
| vfx-027 | Speed-driven particle properties | low | Low value: speed-driven properties. |
| vfx-031 | Distance field particle collision | low | Low value: advanced collision. |
| vfx-033 | Ray traced GPU particle collision | low | Low value: advanced collision. |
| vfx-041 | Point and line particle primitives | low | Low value: extra output type. |
| vfx-044 | Particle-driven scene components | low | Low value: extra output type. |
| vfx-045 | Volumetric fog particle output | low | Low value: extra output type. |
| vfx-051 | Screen-size particle control | low | Low value: particle rendering refinement. |
| vfx-055 | Ribbon cross-section shapes | low | Low value: ribbon shape refinement. |
| vfx-060 | Simulation stages | low | Low value: advanced simulation framework. |
| vfx-061 | Grid data containers for effects | low | Low value: advanced simulation framework. |
| vfx-062 | Particle neighbour queries | low | Low value: advanced simulation framework. |
| vfx-064 | Audio-reactive effects | low | Low value: audio-reactive effects. |
| vfx-066 | Mesh-to-signed-distance-field baking | low | Low value: SDF baking. |
| vfx-069 | Particle-grid liquid simulation | low | Low value: hybrid liquid solver. |
| vfx-071 | Sparse volume textures from VDB | low | Low value: VDB import. |
| vfx-088 | Water debug and scalability controls | low | Low value: water debug controls. |
| vfx-092 | Bloom and lens dirt | low | Low value: lens and halo cosmetics. |
| vfx-093 | Lens flares | low | Low value: lens and halo cosmetics. |
| vfx-099 | Lens distortion and Panini projection | low | Low value: lens and halo cosmetics. |
| vfx-102 | Light halos | low | Low value: lens and halo cosmetics. |
| vfx-106 | Lightweight stateless emitters | low | Low value: performance and caching extras. |
| vfx-107 | Multithreaded custom particle jobs | low | Low value: performance and caching extras. |
| vfx-110 | Simulation caching and replay | low | Low value: performance and caching extras. |
| phy-007 | Body sleeping and wake events | low | Low value: automatic sleeping already works; events and thresholds can follow later. |
| phy-036 | Block, overlap or ignore responses | low | Low value filtering refinement: layer matrix and sensors cover common cases. |
| phy-037 | Named collision presets | low | Low value filtering refinement: named layers and materials exist. |
| phy-038 | Per-collider layer overrides and pair ignores | low | Low value filtering refinement: exclusion groups exist at low level. |
| phy-025 | Tapered capsule shapes | low | Low value shape or query extra. |
| phy-028 | Dual simple and complex collision | low | Low value shape or query extra. |
| phy-052 | Surface UV from hit results | low | Low value shape or query extra. |
| phy-041 | Contact modification callbacks | low | Low value: contact modification callbacks; one-way and conveyor cases are covered in phy-2d-collision. |
| phy-015 | Asynchronous fixed-tick physics | low | Low value: asynchronous physics tick needs a large threading redesign. |
| phy-019 | Selectable solver algorithm | none | No rated value: solver algorithm choice. |
| phy-021 | Broadphase algorithm selection | none | No rated value: broadphase choice. |
| phy-022 | Data-oriented physics engine | none | No rated value and huge: replacing the Rapier backend. |
| phy-108 | Enhanced determinism setting | low | Low value: island-independent determinism setting. |
| phy-103 | Low-level data-oriented 2D physics | low | Low value: low-level 2D batching and threading. |
| phy-055 | Spring and soft limits | low | Low value joint refinement. |
| phy-058 | Joint plasticity | none | No rated value: joint plasticity. |
| phy-059 | Joint projection and stabilisation | low | Low value joint refinement. |
| phy-060 | Reduced-coordinate articulations | low | Low value: reduced-coordinate articulations. |
| phy-065 | Spring-damper body control | low | Low value ragdoll control refinement. |
| phy-076 | Modular rollback movement framework | low | Low value and large: general rollback movement framework. |
| phy-079 | Engine and drivetrain simulation | low | Low value vehicle refinement. |
| phy-080 | Aerofoils and thrusters | low | Low value vehicle refinement. |
| phy-081 | Modular breakable vehicles | low | Low value and large: modular breakable vehicles. |
| phy-086 | Node-based cloth asset authoring | low | Low value and huge: node-based cloth authoring. |
| phy-087 | Machine-learned cloth deformation | none | No rated value and huge: machine-learned cloth deformation. |
| phy-088 | Tetrahedral soft body and muscle simulation | low | Low value and large: tetrahedral muscle simulation. |
| phy-089 | Cached deformation playback | low | Low value and large: cached deformation playback. |
| phy-090 | Strand groom simulation | low | Low value and huge: strand hair simulation. |
| phy-091 | Hair body and self collision | low | Low value: depends on strand hair, which is deferred. |
| phy-092 | Per-LOD hair simulation control | none | No rated value: depends on strand hair, which is deferred. |
| phy-096 | Destruction cache and replay | low | Low value and large: destruction cache and replay. |
| phy-105 | River current and water drag forces | low | Low value: river flow and drag already exist. |
| phy-106 | Real-time fluid simulation | low | Low value and huge: grid smoke, fire, 2D and GPU fluids. |
| phy-113 | Physics record and frame-by-frame replay | low | Low value and large: physics record and replay inspector. |
| ani-039 | Motion matching | medium | Huge: motion matching needs a pose database, feature search and locomotion capture data that the project does not have. |
| ani-076 | Audio-driven facial animation | medium | Audio-driven facial animation needs a trained speech-to-face model or licensed data that is not available here; plan separately. |
| ani-006 | Virtual bones | low | Low value: virtual bones are not needed by any planned node. |
| ani-008 | Swappable skin weight profiles | low | Low value: skin weight profiles. |
| ani-009 | In-editor skin weight and skeleton authoring | low | Low value and huge: in-editor weight and skeleton authoring. |
| ani-017 | Data-driven animation asset selection | low | Low value: graph authoring conveniences. |
| ani-018 | Code-built runtime animation graphs | low | Low value: graph authoring conveniences. |
| ani-019 | State and path solo or mute preview | low | Low value: graph preview convenience. |
| ani-021 | Direct weight blending | low | Low value: direct weight blending can be approximated by chained blends. |
| ani-026 | Predictive dead blending | low | Low value: inertialization covers the transition need. |
| ani-033 | Composite sequences | low | Low value: composite sequences; montage sections cover most uses. |
| ani-037 | Procedural clip processing modifiers | low | Low value: clip processing scripts. |
| ani-040 | Configurable pose search schema and cost biases | low | Low value: depends on deferred motion matching. |
| ani-041 | Trajectory and pose history prediction | low | Low value: depends on deferred motion matching. |
| ani-044 | Distance matching | low | Low value: distance matching. |
| ani-050 | Full-body multi-goal IK | low | Low value advanced rigging (full-body IK). |
| ani-053 | Spline IK | low | Low value advanced rigging (spline IK). |
| ani-054 | Reusable IK rig assets with solver stacks | low | Low value advanced rigging (reusable IK rig assets). |
| ani-056 | In-engine animator control rigs | low | Low value and huge: control rigs. |
| ani-057 | Forward and backward solve rigs | low | Low value: forward and backward solve rigs. |
| ani-058 | Modular auto-rigging | low | Low value and huge: auto-rigging. |
| ani-059 | Automatic FK control rig | low | Low value: FK control rig editing. |
| ani-062 | Layered keyframe editing on a timeline | low | Low value and huge: layered keyframe editing. |
| ani-064 | Baking and recording animation to clips | low | Low value: baking runtime poses to clips. |
| ani-065 | Animation export to interchange files | low | Low value: animation export. |
| ani-067 | Standard humanoid rig mapping and muscle limits | low | Low value: humanoid muscle mapping. |
| ani-072 | Pose assets driven by curves | low | Low value facial feature (pose assets). |
| ani-073 | Script access to morph delta buffers | low | Low value: GPU morph delta buffers. |
| ani-077 | Live mobile face tracking | low | Low value; needs phone face-tracking hardware. |
| ani-078 | Facial animation sharing across characters | low | Low value facial feature (sharing across faces). |
| ani-079 | Live motion capture streaming | low | Low value; needs motion capture hardware. |
| ani-080 | GPU compute deformer graphs | low | Low value: deformer graphs. |
| ani-081 | Machine-learned mesh deformers | low | Low value and huge: ML deformers need training data. |
| ani-083 | Baked vertex cache playback | low | Low value: baked vertex cache playback. |
| ani-091 | Selectable and custom compression codecs | low | Low value compression; keyframe reduction is covered by ani-clip-curves-sync. |
| ani-092 | Curve compression | low | Low value: curve compression can follow once float curves exist. |
| ani-095 | Animation time budgeting | low | Low value: time budgeting can follow ani-crowd-performance. |
| ani-097 | Animation update timing modes | low | Low value: update timing modes. |
| ani-099 | Recorded rewind debugging of animation | low | Low value: recorded rewind debugging. |
| ani-103 | 2D inverse kinematics | low | Low value: 2D IK can follow ani-2d-skeletal. |
| ani-109 | Runtime customizable character generation | low | Low value and huge: runtime part merging and character generation. |
| ani-110 | Strand-based hair and fur grooms | low | Low value and huge: strand hair. |
| ani-113 | Paired contextual animations | low | Low value: multi-actor paired animation; motion warping in ani-root-motion is its prerequisite. |
| ani-117 | Rig transform hierarchy stripping | low | Low value: stripping bone entities. |
| aud-016 | Speaker panning for stereo and surround | medium | Huge: quad and 5.1/7.1 need the stereo-only mixer, acoustic and binaural output path rewritten; also covers surround I/O left out of aud-003. |
| aud-073 | Load behaviour and priming control | medium | Already planned: optimisation-0.12 nodes asset-audio (background streaming decode) and asset-triggers (preload request, readiness, release). |
| aud-014, aud-015, aud-021, aud-028, aud-031, aud-121 | - | - | Low value spatial shaping and split-screen listeners. |
| aud-017, aud-022, aud-032, aud-052, aud-059 | - | - | Low value plugin points and source buses. |
| aud-018, aud-038 | - | - | Low value ambisonics and per-bus devices; large output-path work. |
| aud-007, aud-008, aud-063, aud-064, aud-065 | - | - | Low value waveform editor, tracker, MIDI and OSC. |
| aud-048, aud-049, aud-050, aud-054, aud-056, aud-057 | - | - | Low value extra effects and graph features. |
| aud-067, aud-070, aud-071, aud-074 | - | - | Low value analysis, loudness, recording and cache budget. |
| aud-082, aud-083, aud-084 | - | - | Low value moderation and speech recognition; need models or services. |
| aud-093, aud-094 | - | - | Low value and need DualSense hardware. |
| aud-099, aud-100, aud-104, aud-106, aud-107, aud-108, aud-109, aud-110, aud-111 | - | - | Low value video extras. |
| aud-027, aud-039 | - | - | Value none: authored convolution reverb and external middleware routing. |
| gam-082 | Asynchronous saving and loading | medium | Already planned: optimisation-0.12 node runtime-io moves saves and loads to persistent workers with nonblocking completion. |
| gam-013 | Editor construction-time scripting | low | Low value: editor construction scripting. |
| gam-020 | Modular feature plugins | low | Low value and large: runtime feature plugins need a code-loading design. |
| gam-027 | Tag and shared components | low | Low value ECS refinement. |
| gam-028 | Enableable components | low | Low value ECS refinement. |
| gam-031 | Entity simulation and visual level of detail | low | Low value and large: crowd simulation and representation LOD. |
| gam-040 | Editor automation in Python | low | Low value: MCP and CLI already automate the editor. |
| gam-071 | Hierarchical gameplay tag dictionary | low | Low value: tag dictionary. |
| gam-077 | Layered global data registries | low | Low value: layered data registries; can follow gam-data-assets. |
| gam-079 | Managed asset identities and bundles | low | Low value: asset bundles. |
| gam-080 | Presets for reusing settings | low | Low value: settings presets. |
| gam-093 | Flight stick, wheel and HID devices | low | Low value; verification needs flight stick or wheel hardware. |
| gam-095 | Pen and stylus input | low | Low value; needs pen hardware. |
| gam-096 | Multi-touch input | low | Low value; needs touch hardware. |
| gam-097 | On-screen virtual controls | low | Low value; depends on touch input. |
| gam-098 | Motion sensor input | low | Low value; needs motion sensor hardware. |
| gam-102 | Advanced controller device properties | low | Low value; needs specific controller hardware. |
| gam-114 | In-editor translation editing | low | Low value: in-editor translation editing. |
| ais-065 | Entity simulation debugger | medium | Huge: a live entity and system access debugger with write breakpoints needs access hooks that bevy_ecs does not expose; reconsider as an entity inspector after ais-live-debug provides the channel. |
| ais-048 | On-demand navmesh around agents | low | Low value navmesh tile tuning; possible follow-up after ais-navmesh-tiles. |
| ais-049 | Multi-resolution navmesh tiles | low | Low value navmesh tile tuning; possible follow-up after ais-navmesh-tiles. |
| ais-061 | Mass entity network replication | low | Low value mass-scale work (compact crowd replication); overlaps the networking area. |
| ais-062 | Per-entity state logic at scale | low | Low value mass-scale work (signal-driven state logic). |
| ais-063 | Mass crowd force-based avoidance | low | Low value mass-scale work (very large crowd solver). |
| ais-064 | Lane graph navigation | low | Low value: authored lane graphs and traffic are a separate large system. |
| ais-068 | Smart objects persist when unloaded | low | Low value: smart object persistence across unloaded cells. |
| ais-109 | Mass entity templates from data assets | low | Low value: trait-composed entity assets; prefab spawning in ais-population covers the common case. |
| ais-072 | ONNX model import | low | Low value ML inference extra (model asset kind). |
| ais-073 | Selectable CPU and GPU backends | low | Low value ML inference extra; a GPU backend is a large separate effort. |
| ais-074 | Render-graph integrated inference | low | Low value and huge: render-graph GPU inference. |
| ais-075 | Inference spread across frames | low | Low value ML inference extra; inference already runs off the frame thread. |
| ais-076 | Model weight quantization | low | Low value ML inference extra (quantization tooling). |
| ais-077 | Model graph editing | low | Low value ML inference extra (model graph editing). |
| ais-078 | Model encryption | low | Low value ML inference extra (model encryption). |
| ais-079 | Neural post-process effects | low | Low value and huge: neural post-processing. |
| ais-080 | Machine-learned mesh deformer | low | Low value and huge: ML mesh deformer. |
| ais-082 | Reinforcement learning of game agents | low | Low value and huge: reinforcement learning stack. |
| ais-083 | Imitation learning from demonstrations | low | Low value and huge: imitation learning. |
| ais-084 | Multi-agent cooperative and self-play training | low | Low value and huge: multi-agent training. |
| ais-085 | Curriculum and domain randomization | none | No rated value; part of the ML training stack that is not planned. |
| ais-086 | Intrinsic exploration rewards | none | No rated value; part of the ML training stack that is not planned. |
| ais-087 | Rich agent sensors | low | Low value: part of the ML training stack that is not planned. |
| ais-088 | External training API and custom trainers | low | Low value: part of the ML training stack that is not planned. |
| ais-089 | Parallel training instances and metrics | low | Low value: part of the ML training stack that is not planned. |
| ais-097 | GPU procedural generation | low | Low value and huge: GPU procedural generation. |
| ais-098 | Shape grammar modular assembly | low | Low value: shape grammar assembly is a separate large system. |
| ais-102 | Procedural vegetation creation | low | Low value and huge: procedural vegetation generator. |
| net-095 | Store entitlements and commerce | medium | Store catalogue, DLC ownership and purchases need a Steamworks partner account with configured store items, which nobody here is known to have. |
| net-005 | Distributed authority | low | Low value, large: distributed authority. |
| net-006 | Multi-server replication and proxying | none | No value rating and huge: multi-server replication. |
| net-014 | Packet compression with trained dictionaries | low | Low value: compression, WebSocket transport and replication scaling or tuning group. |
| net-015 | WebSocket transport for browser play | low | Low value: browser transport. |
| net-030 | Networked object pooling | low | Low value: replication tuning group. |
| net-036 | Network dormancy | low | Low value: replication tuning group. |
| net-039 | High-scale data-oriented replication system | low | Low value, large: high-scale replication backend. |
| net-040 | Grouped atomic replication | low | Low value: replication tuning group. |
| net-041 | Replication schema variants | low | Low value: replication tuning group. |
| net-043 | Custom network serialization | low | Low value: replication tuning group. |
| net-047 | Lightweight out-of-match beacon connections | low | Low value: beacon connections. |
| net-060 | Switching between predicted and interpolated | low | Low value: prediction convenience group. |
| net-063 | Client anticipation without full rollback | low | Low value: prediction convenience group. |
| net-068 | Network ownership and traffic visualization | low | Low value: visual debugging; can follow net-diagnostics. |
| net-070 | Simulated thin clients for load testing | low | Low value: load-testing bots; can follow net-dedicated-server. |
| net-077 | Match backfill | low | Low value: matchmaking backfill. |
| net-085 | Speech transcription and text-to-speech | low | Low value, large: speech services. |
| net-086 | Automated text and voice moderation | low | Low value: moderation and safety group. |
| net-087 | Player reports | low | Low value: moderation and safety group. |
| net-089 | Client integrity anti-cheat | low | Low value, large: anti-cheat needs vendor integration. |
| net-093 | Username and password accounts | low | Low value, large: password account service. |
| net-094 | Account linking across platforms | low | Low value: account linking; can follow net-online-identity. |
| net-097 | Data access classes and protected data | low | Low value, large: backend data and economy group. |
| net-098 | Querying and shared game data | low | Low value, large: backend data and economy group. |
| net-101 | Leaderboard resets, tiers and buckets | low | Low value: leaderboard resets and tiers; can follow net-backend-services. |
| net-103 | Virtual economy and inventory | low | Low value, large: backend data and economy group. |
| net-105 | Analytics dashboards and funnels | low | Low value, huge: analytics dashboards. |
| net-107 | Audience targeting and A/B testing | low | Low value, large: audience targeting and A/B testing. |
| net-116 | Replay storage backends and live streaming | low | Low value, large: replay storage and live streaming. |
| net-122 | Split-screen players over one connection | low | Low value, large: split-screen over one connection. |
| net-129 | Backend environments | low | Low value: separate server instances already give environment separation. |
| uiu-109 | Threaded loading screens | medium | Huge: needs scene loading moved off the game thread (crates/engine-project/src/runtime/scene.rs is synchronous), a runtime architecture change outside the UI area. |
| uiu-003 | Game-object-based scene UI | low | Low value: would rework the single-component widget tree into scene objects. |
| uiu-012 | Component extensions on any widget | low | Low value: widget behaviour extensions would rework the node model. |
| uiu-103 | View-model architecture with change notification | low | Low value: would rework the data binding model. |
| uiu-088 | UI event routing with capture and bubbling | low | Low value: would rework event routing. |
| uiu-025 | Splitter panes | low | Low value: minor widget. |
| uiu-029 | Dropdowns and combo boxes | low | Low value: minor widget convenience. |
| uiu-071 | Clickable hyperlinks in text | low | Low value: minor text convenience. |
| uiu-072 | Custom inline decorators | low | Low value: minor text extension. |
| uiu-125 | Selectable read-only text | low | Low value: minor text convenience. |
| uiu-123 | Auto-scrolling marquee text | low | Low value: minor text convenience. |
| uiu-127 | Asynchronous image loading with placeholder | low | Low value: on-demand image loading placeholder. |
| uiu-053 | Runtime font import from TrueType/OpenType | low | Low value: font pipeline refinement. |
| uiu-057 | Font subsetting | low | Low value: font pipeline refinement. |
| uiu-086 | Ray-based and XR UI interaction | low | Low value: needs XR hardware to verify. |
| uiu-089 | Multi-touch and gestures | low | Low value: needs touch hardware and platform support to verify. |
| uiu-098 | Text-to-speech announcements | low | Low value: needs platform speech support. |
| uiu-049 | Group opacity and subtree effects | low | Low value: compositing refinement. |
| uiu-108 | Parallel UI tessellation | none | No rated value: parallel tessellation optimisation with no present demand. |
| wld-009 | Multi-scene lighting and occlusion baking | low | Low value, large: multi-scene and occlusion baking. |
| wld-016 | Real-time multi-user editing | low | Low value and huge: real-time multi-user editing. |
| wld-018 | Configurable streaming sources | low | Low value: custom streaming source shapes. |
| wld-019 | Multiple streaming grids | low | Low value: per-class streaming grids. |
| wld-025 | Server and client load filtering | low | Low value: server or client load filtering. |
| wld-027 | Toggleable feature plugins | low | Low value, large: toggleable feature plugins. |
| wld-028 | Tiled world composition (legacy) | none | No value: legacy tiled composition; proxy levels already covered by optimisation-0.12 node world-lods. |
| wld-029 | Baked entity scene streaming | low | Low value: baked binary cell format. |
| wld-030 | Address-based content loading | medium | Already planned: optimisation-0.12 nodes asset-runtime and asset-triggers (demand loading, request and release with limits). |
| wld-033 | Double-precision simulation and effects | low | Low value and huge: double-precision physics and particles. |
| wld-035 | Geospatial georeferencing | none | No value, large: georeferencing. |
| wld-043 | Packed instanced level assemblies | low | Low value: packed instanced assemblies. |
| wld-046 | Runtime playback controls | none | No value rating: playback start offset and keep-or-restore option; may come free with wld-sequence-tracks. |
| wld-055 | Custom track, clip and marker types | low | Low value, large: custom track and marker types. |
| wld-060 | Shot takes and switching | low | Low value: shot takes. |
| wld-061 | Editorial sequence organisation | none | No value, large: editorial organisation. |
| wld-062 | Reusable relative animation templates | low | Low value: relative animation templates. |
| wld-067 | Conditional track playback | low | Low value: conditional tracks. |
| wld-069 | Editor scripting of sequences | low | Low value: batch editor scripting of sequences. |
| wld-070 | FBX animation interchange | low | Low value, large: FBX interchange. |
| wld-071 | Alembic geometry cache playback | low | Low value, large: Alembic caches. |
| wld-072 | Edit decision list exchange | none | No value: edit decision list exchange. |
| wld-073 | Live sequence playlist triggering | low | Low value: live sequence playlists. |
| wld-074 | Video playback in worlds | none | No value rating: stock hosts not inserting RuntimeVideos; belongs to a video or host area. |
| wld-075 | Physical cinematic camera | low | Low value: physical camera model. |
| wld-082 | State-driven and clear-shot selection | low | Low value: state-driven and clear-shot selection. |
| wld-087 | Storyboard overlay | none | No value: storyboard overlay. |
| wld-090 | Live motion data streaming | low | Low value and needs motion capture hardware nobody here has. |
| wld-091 | Facial performance capture from phone | none | No value, huge: needs phone face-capture hardware. |
| wld-092 | Handheld virtual camera | none | No value: needs handheld virtual camera hardware. |
| wld-093 | Timecode and genlock sync | none | No value: needs timecode and genlock hardware. |
| wld-095 | Render job queue and presets | low | Low value: render job queue and presets. |
| wld-096 | Node-based render configuration | none | No value, large: node-based render configuration. |
| wld-097 | Temporal and spatial sample accumulation | low | Low value: sample accumulation for final frames. |
| wld-098 | Path-traced final frames | low | Low value; authored-camera progressive ray tracing is already planned in path-tracing node camera. |
| wld-099 | Render passes and EXR compositing output | low | Low value, large: render passes and EXR. |
| wld-100 | High-resolution tiled rendering | low | Low value: tiled high-resolution rendering. |
| wld-103 | Panoramic capture | none | No value: panoramic capture. |
| wld-104 | In-camera LED wall visual effects | none | No value, huge: needs an LED wall stage. |
| wld-105 | Synchronized multi-display clusters | none | No value, huge: needs a multi-display cluster. |
| wld-106 | LED stage light cards and grading | none | No value, huge: needs LED stage hardware. |
| wld-107 | Professional video input and output | none | No value, huge: needs professional video I/O hardware. |
| wld-108 | Real-time compositing and chroma key | none | No value, large: live compositing needs video input hardware. |
| wld-109 | Lens and camera calibration | none | No value, large: lens calibration needs physical cameras. |
| wld-110 | Stage lighting control over DMX | none | No value, large: needs DMX lighting hardware. |
| wld-111 | Remote stage machine orchestration | none | No value, huge: needs stage machines. |
| wld-112 | VR virtual location scouting | none | No value, huge: needs VR headset scouting setup. |
| wld-119 | Level state snapshots | low | Low value: level snapshots. |
| wld-120 | Scene variant sets | low | Low value: variant sets. |
| wld-121 | Remote control of a running world | low | Low value, large: remote control server, which would open a network surface. |
| wld-122 | Show-control protocol input and output | low | Low value: OSC send and receive. |
| edt-003 | Multi-pane viewport layouts | low | Low value: extra layout convenience; revisit after the shell node. |
| edt-032 | Locked and multiple inspectors | low | Low value: extra inspector convenience; revisit after the inspector node. |
| edt-033 | Bulk property table editing | low | Low value: bulk table editing; scripted batch edits cover it for now. |
| edt-035 | Property presets | low | Low value: extra inspector convenience; revisit after the inspector node. |
| edt-037 | Quick-access asset drawer | low | Low value: asset organisation convenience; revisit after the asset browser node. |
| edt-039 | Collections, favourites and labels | low | Low value: asset organisation convenience; revisit after the asset browser node. |
| edt-045 | Structured query syntax and saved searches | low | Low value: structured queries; revisit after the search window in the shell node. |
| edt-046 | Semantic asset search | low | Low value: semantic asset search needs an AI index, a large separate piece. |
| edt-010 | High resolution viewport capture | low | Low value: viewport capture extras; CLI and MCP capture already exist. |
| edt-049 | Level state snapshots and selective restore | low | Low value: level snapshots; revisit after the merge work in edt-scene-safety. |
| edt-054 | Background task progress and cancel | low | Low value: background-task work is partly covered by optimisation-0.12 node interactive-io. |
| edt-062 | Third-party version control providers | low | Low value: third-party version control providers need services or accounts nobody here has. |
| edt-063 | Artist-focused version control client | low | Low value: an artist version control client is a large separate product. |
| edt-073 | Model and animation FBX export | low | Low value: mesh and animation export; external content tools cover it. |
| edt-078 | Mesh booleans, cutting and trimming | low | Low value: large advanced mesh editing done in external content tools. |
| edt-079 | Mesh repair | low | Low value: mesh repair done in external content tools. |
| edt-080 | Remeshing, subdivision and simplification | low | Low value: remesh and subdivision done in external content tools; simplification exists as a library. |
| edt-081 | Lattice and parametric deformers | low | Low value: deformers done in external content tools. |
| edt-093 | Vertex colour and blend weight painting | low | Low value: large mesh painting done in external content tools. |
| edt-096 | Automatic unwrap and projection | low | Low value: UV projection done in external content tools; lightmap unwrap exists. |
| edt-098 | UDIM and multiple UV channel management | low | Low value: UDIM and UV channel management. |
| edt-099 | Mesh-to-texture baking | low | Low value: large baking tool done in external content tools. |
| edt-101 | Non-destructive texture adjustments | low | Low value: texture adjustments done in external image editors. |
| edt-077 | Face, edge and vertex editing | low | Low value and huge: full mesh element modelling. |
| edt-088 | Mesh vertex sculpting | low | Low value and huge: mesh sculpting application. |
| edt-089 | Dynamic topology sculpting | low | Low value and huge: dynamic topology sculpting. |
| edt-094 | Direct texture painting | low | Low value and huge: direct texture painting application. |
| edt-097 | Manual UV editor | low | Low value and huge: manual UV editor. |
| edt-106 | Curve retime, filter and extrapolation tools | low | Low value: advanced curve tools; revisit after the timeline node. |
| edt-111 | In-editor control rigging | low | Low value and huge: in-editor control rigging. |
| edt-113 | Gameplay and camera take recording | low | Low value: take recording; revisit after the timeline node. |
| edt-116 | Visual asset diff | low | Low value and large: visual revision diff; revisit after edt-scene-safety. |
| ast-036 | Addressable content management | medium | Already planned: optimisation-0.12/asset-runtime and optimisation-0.12/asset-triggers (stable handles, asset groups, request and release). |
| ast-047 | Runtime bundle memory management | medium | Already planned: optimisation-0.12/asset-runtime and optimisation-0.12/asset-triggers (release, bounded and deduplicated residency). |
| ast-053 | GPU texture compression per platform | high | Already planned: performance/block-textures (BC7/BC5 with RGBA8 fallback). ASTC and ETC2 matter only once mobile hosts exist. |
| ast-060 | Mobile builds | medium | Huge: new application hosts, lifecycle and packaging; also needs devices and store accounts. |
| ast-061 | Web builds | medium | Huge: new browser host, input and audio bridge and web packaging. |
| ast-077 | Live code patching | medium | Huge: in-place patching of compiled Rust has no supported toolchain path; scripts, graphs and shaders already hot reload. |
| ast-119 | Cross-platform builds from one host | medium | Needs other-OS hardware and SDKs (Apple SDK, per-architecture linkers); native CI hosts already build each platform. |
| ast-003 | Universal Scene Description pipeline | low | Low value specialised format importer; the importer registry lets projects add it. |
| ast-004 | Alembic cache import | low | Low value specialised format importer. |
| ast-007 | SpeedTree vegetation import | low | Low value specialised format importer. |
| ast-008 | MaterialX material import | low | Low value specialised format importer. |
| ast-009 | LiDAR point cloud import | low | Low value; needs both an importer and point cloud rendering. |
| ast-005 | CAD and DCC scene conversion | none | No value rating (none) and huge. |
| ast-021 | Reusable import and component presets | low | Low value asset workflow extra; revisit after ast-asset-database. |
| ast-030 | Asset migration between projects | low | Low value asset workflow extra; revisit after ast-asset-database. |
| ast-092 | Static project auditing | low | Low value audit rules; revisit after ast-asset-database. |
| ast-032 | Shared import cache server | low | Low value team-scale build infrastructure. |
| ast-051 | Multi-process cooking | low | Low value team-scale build infrastructure. |
| ast-080 | Distributed build acceleration | low | Low value team-scale build infrastructure. |
| ast-081 | Build farm and CI orchestration | low | Low value team-scale build infrastructure. |
| ast-083 | Containerized builds | low | Low value build infrastructure. |
| ast-044 | Versioned binary patching | low | Low value; chunk-level content updates in ast-content-archive cover the main need. |
| ast-052 | Cook-on-the-fly to devices | low | Low value; needs target devices. |
| ast-046 | Platform store asset delivery | low | Low value platform item needing store accounts. |
| ast-063 | Console builds | low | Low value and huge; needs console hardware and licensed SDKs. |
| ast-066 | One-click deploy to device | low | Low value; needs target devices. |
| ast-067 | Platform SDK setup automation | low | Low value platform SDK setup automation. |
| ast-074 | Deterministic reproducible builds | low | Low value binary reproducibility work. |
| ast-087 | Tests on target devices | low | Low value; needs target devices. |
| ast-094 | Remote device profiling | low | Low value remote profiling; needs devices. |
| ast-090 | Code coverage reporting | low | Low value: external Cargo coverage tools already work. |
| ast-091 | Memory and thread sanitizers | low | Low value: external sanitizer tools already work. |
| ast-097 | Frame-by-frame draw inspection | low | Low value: RenderDoc and PIX already cover draw inspection. |
| plt-008 | Android target | medium | Huge: a whole mobile host, plus devices and store accounts. |
| plt-009 | iOS and iPadOS target | medium | Huge: needs iOS devices and an Apple developer account. |
| plt-023 | Per-platform content cooking | medium | Texture cooking is already planned in block-textures (performance plan); audio streaming in asset-audio. Per-target variants matter only once non-desktop targets exist. |
| plt-025 | Browser target via WebAssembly | medium | Huge: a new browser host, audio, input, threading model and packaging. |
| plt-030 | PlayStation targets | medium | Huge; needs registered console developer accounts and hardware. |
| plt-031 | Xbox targets | medium | Huge; needs registered console developer accounts and hardware. |
| plt-032 | Nintendo Switch targets | medium | Huge; needs registered console developer accounts and hardware. |
| plt-118 | Resolution scaling | high | Already planned: resolution (performance plan) adds dynamic resolution and a 4K preset. |
| plt-002 | Windows on Arm | low | Low; needs Windows Arm64 CI or hardware. |
| plt-011 | Mobile renderer paths | low | Low; no mobile host. |
| plt-012 | Mobile frame pacing | low | Low; no mobile host. |
| plt-013 | Thermal and power adaptation | low | Low; no mobile host. |
| plt-014 | Split asset delivery for store size limits | low | Low; no mobile host or store. |
| plt-016 | Native platform plug-ins | low | Low; Java and Objective-C bridges need a mobile host. |
| plt-017 | Runtime permissions | low | Low; mainly mobile permissions. |
| plt-018 | Deep linking | low | Low; per-OS URL registration not needed yet. |
| plt-019 | Mobile accessibility support | low | Low; no mobile host. |
| plt-020 | In-editor mobile preview | low | Low device tooling; no mobile target. |
| plt-021 | Live play to device | low | Low device tooling; no mobile target. |
| plt-022 | One-click deploy to devices | low | Low device tooling; no mobile target. |
| plt-026 | WebGPU rendering | low | Low; follows the deferred browser target. |
| plt-027 | Browser scripting interop | low | Low; follows the deferred browser target. |
| plt-028 | Browser asset caching | low | Low; follows the deferred browser target. |
| plt-033 | TV safe zone preview | low | Low; TV safe zone mainly for consoles. |
| plt-038 | Shared engine instance across surfaces | low | Low; multi-surface hosting is a large niche. |
| plt-039 | Stream rendered game to browsers | low | Low; large streaming stack. |
| plt-040 | Remote input from streaming viewers | low | Low; follows streaming. |
| plt-041 | Streaming signalling and matchmaking servers | low | Low; follows streaming. |
| plt-044 | XR provider plug-in architecture | low | Low; only one XR backend. |
| plt-045 | Apple Vision Pro support | low | Low and huge; needs Apple hardware. |
| plt-046 | Android XR support | low | Low and huge; needs an Android host and hardware. |
| plt-049 | Runtime controller models | low | Low XR device extension; needs hardware to verify. |
| plt-050 | Extra body trackers | low | Low XR device extension; needs trackers. |
| plt-051 | Hand joint tracking | low | Low XR device extension; needs hardware. |
| plt-052 | Hand pose gesture recognition | low | Low; follows hand tracking. |
| plt-053 | Eye gaze tracking | low | Low XR device extension; needs eye-tracking hardware. |
| plt-059 | Desktop spectator view | low | Low; a separate spectator camera can follow plt-xr-host. |
| plt-065 | Application frame synthesis | low | Low and large; needs headset hardware. |
| plt-070 | Cross-platform AR framework | low | Low and huge AR support; needs mobile host and devices. |
| plt-071 | Plane detection | low | Low AR; follows plt-070. |
| plt-072 | AR ray casting | low | Low AR; follows plt-070. |
| plt-073 | World anchors | low | Low AR; follows plt-070. |
| plt-096 | Server-hosted title files and remote config | low | Low live-operations backend. |
| plt-098 | In-app purchases | low | Low; purchases need store accounts. |
| plt-099 | Virtual economy backend | low | Low and large backend service. |
| plt-102 | Local notifications | low | Low; mainly mobile. |
| plt-104 | Motion sensors | low | Low; needs sensor hardware to verify. |
| plt-107 | Task graph with dependencies | low | Low; bevy_ecs ordering and task pools cover common use. |
| plt-125 | Downloadable content delivery and patching | low | Low and large; needs content hosting, and Steam depots cover Steam titles. |
| plt-127 | Gameplay analytics | low | Low; can later reuse the opt-in upload path from plt-crash-report. |
| plt-006 | Universal Windows Platform | none | No value; obsolete target. |
| plt-010 | Apple TV target | none | No value; tvOS host is huge. |
| plt-015 | On-demand resources | none | No value; Apple store feature needing an account. |
| plt-029 | Social instant-game publishing | none | No value; needs web builds and accounts. |
| plt-034 | Embedded Linux and QNX | none | No value; embedded targets. |
| plt-042 | Remote editor streaming | none | No value; editor streaming. |
| plt-047 | Console VR headsets | none | No value; console accounts and hardware. |
| plt-060 | In-VR scene scouting | none | No value; huge in-VR editor. |
| plt-069 | Play boundary control | none | No value; needs headset hardware. |
| plt-074 | Persistent and shared cloud anchors | none | No value; AR cloud service. |
| plt-075 | Geographic location anchors | none | No value; AR geographic service. |
| plt-076 | Image tracking | none | No value; AR without a mobile host. |
| plt-077 | 3D object tracking | none | No value; AR without a mobile host. |
| plt-078 | Face tracking | none | No value; AR without a mobile host. |
| plt-079 | Body tracking | none | No value; AR without a mobile host. |
| plt-080 | Environment occlusion | none | No value; AR without a mobile host. |
| plt-081 | Environment meshing | none | No value; AR without a mobile host. |
| plt-082 | Real-world lighting estimation | none | No value; AR without a mobile host. |
| plt-083 | Point clouds and 3D bounding boxes | none | No value; AR without a mobile host. |
| plt-094 | User privilege checks | none | No value; needs platform accounts. |
| plt-097 | Serverless game logic | none | No value; hosted service. |
| plt-100 | In-game advertising | none | No value; needs ad network accounts. |
| plt-101 | Ad mediation | none | No value; needs ad network accounts. |
| plt-103 | Remote push notifications | none | No value; needs push service accounts and mobile. |
| plt-105 | Environmental and activity sensors | none | No value; mobile sensors. |
| plt-106 | Foldable hinge angle | none | No value; foldable devices. |
| plt-121 | Screen safe area and orientation API | none | No value for desktop. |
| plt-123 | Mobile device vibration and haptics | none | No value; no mobile target. |
| plt-128 | Anti-cheat integration | low | Not in the input gap list; anti-cheat needs a vendor account. |
| plt-129 | User-generated content and mod sharing | medium | Not in the input gap list; Steam Workshop code already exists. |

## Parts not planned

Parts of a planned gap that no plan node delivers.

| Gap | Part | Reason |
| --- | --- | --- |
| lit-060 | Script placement of probes at runtime | Runtime probe authoring API is deferred as lit-119 in docs/features/deferred.md. |
| lit-077 | TLAS refit | wgpu 30 has no TLAS refit, so the TLAS is rebuilt. |
| lit-077 | Hardware ray tracing on backends other than Vulkan | wgpu ray query is experimental and engine-render-rt has verified it on Vulkan only; DX12 also needs DXC and shader model 6.5 (status.rs), so each further backend needs its own hardware validation. |
| lit-041 | Software-traced GI from off-screen geometry | The fallback here is the screen-space trace; off-screen software tracing needs the distance-field or surface-cache subsystems already deferred (lit-032, lit-037, lit-042). |
| phy-115 | Wind driving hair | Strand hair simulation does not exist and is deferred as phy-090 in docs/features/deferred.md. |
| lit-095 | Fog inside the sky capture | Fog is tinted from the sky capture, so capturing fog would feed it back into itself. |
| mat-109 | Persisting the compiled pipeline cache on disk between runs | wgpu offers a persistent pipeline cache only on Vulkan, and creating it from stored data is an unsafe call while the workspace forbids unsafe code; load-time warm-up delivers precompilation on every backend. |
| ast-058 | Persisted on-disk pipeline cache | Same wgpu and unsafe-code limit as mat-109; the precompile step is delivered by the warm-up. |
| mat-082 | Gamma colour-space rendering option | The engine shades only in linear space; a gamma mode would need a second variant of every lighting and post pipeline. |
| ren-017 | Barrier inspection | wgpu manages resource barriers internally and exposes none to the engine. |
| ren-017 | Graphical render graph inspector | The engine has no render graph (recorded as rejected in docs/rendering-architecture.md); the pass and resource listing is the inspection surface. |
| vfx-005 | Hand-written HLSL source | The engine's shaders are WGSL; custom particle code is written in WGSL. |
| vfx-083 | Ray-traced reflection on water | The promise names reflection without a technique; this node delivers screen-space and environment-map reflection, and no node adds displaced water surfaces to ray tracing. |
| phy-043 | Speculative CCD for fast rotating bodies | Rapier 0.36.1 soft CCD widens the contact prediction distance from linear velocity only (narrow_phase/pair_update.rs), so spin alone is not predicted. |
| phy-117 | Per-body depenetration velocity cap | Rapier 0.36.1 exposes this only project-wide in IntegrationParameters. |
| phy-071 | Swimming and buoyancy for 2D characters | engine.WaterBody and engine.Buoyancy are 3D only (buoyancy requires PhysicsBody3D). |
| phy-120 | A script handler run on every physics substep | Script handlers are dispatched once per runtime tick (docs/scripting.md) and the physics step has no script dispatch; the gap accepts a public or script callback, and the public Rust substep callback covers it. |
| ani-084 | Storing the bake in mesh UV channels instead of textures | The gap accepts textures or UVs; the second UV channel carries lightmap coordinates, so bakes are stored in textures. |
| ani-082 | Recomputing normals and tangents after custom deformers move vertices | The engine has no custom vertex deformer (only morphs and skinning), and ani-080 and ani-081 deformers are deferred in docs/features/deferred.md. |
| aud-005 | Lossy codec choice with adjustable quality at cook time | The engine only decodes Vorbis and MP3 (symphonia); it has no lossy encoder, and adding one needs a new native dependency and licence review. ADPCM is the compressed choice here. |
| aud-003 | Surround output | The mixer is stereo only; deferred as aud-016 in docs/features/deferred.md. |
| aud-075 | Quad and 5.1/7.1 speaker modes | The mixer, acoustic and binaural path is stereo only; surround is already deferred as aud-016 in docs/features/deferred.md. |
| aud-076 | Logging in to a hosted voice service | A hosted service needs an operated backend outside the engine; channels run on the project's own server. |
| gam-039 | State-preserving hot patching of native Rust code | Native Rust cannot be patched in the running process; native changes rebuild and restart. |
| ais-054 | Adaptive velocity sampling as a second avoidance algorithm | The existing ORCA solver fills this role; a sampling solver would duplicate it. |
| plt-091 | A hosted voice service independent of a game session | Engine voice runs over the game session and no node owns a voice media server; this node covers hosted text chat and voice over a relayed session. |
| net-092 | Console platform sign-in providers | Console targets are deferred in docs/features/deferred.md (plt-030, plt-031, plt-032): they need licensed SDKs and hardware. The custom provider seam accepts them later. |
| net-079 | Invites across different games | The engine online service is deployed for one game and has no cross-title account network; cross-platform invites go through the engine identity and Steam. |
| uiu-023 | Reading notch and rounded-corner insets from a mobile or console operating system | No mobile or console host exists (docs/features/deferred.md); desktop insets are authored or host-provided. |
| uiu-031 | Touch drag and touch inertia scrolling | Touch input is deferred (gam-096 in docs/features/deferred.md: needs touch hardware); inertia is delivered for pointer drag. |
| uiu-067 | Keyboards of touch devices and consoles | No mobile or console host exists (docs/features/deferred.md); this node covers the Steam platform keyboard request and the built-in fallback. |
| edt-070 | Static analysis of code | Game code is Rust, checked by cargo and clippy; the engine has no code analyser and no plan node owns one. |
| edt-083 | Mesh generation and editing calls from graph and text scripts | The engine's scripting library for this is native Rust (engine::mesh_edit); the script host has no mesh value or mesh asset handle and no plan node adds one. |
| edt-100 | Array slice preview | The engine has no texture array asset type to preview and no node adds one. |
| edt-061 | Check-out as an exclusive file lock | Git working copies are editable without check-out and locking needs a lock server such as git LFS. |
| edt-009 | Emulating another platform's GPU and graphics API output | The editor renders only on the host adapter; preview applies the platform profile settings. |
| ast-070 | Console and mobile store package formats | The engine has no console or mobile targets. |
| ast-106 | Capturing native faults that do not panic (access violation, stack overflow, abort) | The workspace forbids unsafe code, which a native fault handler needs. |
| ren-009 | A separate low-end renderer implementation | Tiers select pass sets on the one wgpu pipeline; a distinct low-end renderer targets mobile-class hosts, which the engine lacks (plt-011 is deferred). |
| plt-084 | Adapters for other stores and consoles | Needs platform developer accounts and SDKs; the interface is backend neutral. |
| plt-122 | Mobile and console software keyboards | No mobile or console host exists. |
| plt-068 | Vendor passthrough extensions beyond environment blend modes | Vendor specific and unverifiable without a headset. |
| plt-058 | AR interaction simulation | The engine has no AR features to simulate (plt-070 to plt-073 are deferred in docs/features/deferred.md). |
| ani-111 | Import-time generation of skeletal mesh LOD chains | Authored chains are accepted; import-time generation is not planned. |
| ast-049 | Compressed texture formats other than BC | The targets are desktop, where BC with an RGBA8 fallback serves; no target needs another format. |
| plt-043 | Verification of the OpenXR host on a worn headset | Head tracking needs a worn headset. |
| plt-048 | Verification of controller tracking on hardware | Tracking needs a worn headset. |
| plt-056 | Verification of controller haptics on hardware | Haptics need a worn headset. |
