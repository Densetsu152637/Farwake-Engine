# Animation

[All areas](README.md)

## Skeletal core

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-001 | [Skeletal mesh animation with GPU/CPU skinning](https://dev.epicgames.com/documentation/unreal-engine/skeletal-mesh-animation-system-in-unreal-engine). Deforms a mesh by weighted bone transforms, evaluated on CPU or GPU. | Skeletal Mesh Animation System | Skinned Mesh Renderer | present | crates/engine-animation/src/skeleton.rs:129 skin_vertices; crates/engine-project-sim/src/simulation/skinning.rs:365 backend or CPU; crates/engine-desktop/src/skin_compute.rs:68 GpuSkin::into_resource (GPU is opt-in) |
| ani-002 | [Animation clip assets and playback](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim/animation-clips). Stores keyframed bone and property curves and plays them with speed, looping and time control. | Animation Sequences | Animation Clips | present | crates/engine-project-core/src/simulation/clip.rs (ClipDocument); crates/engine-project-core/src/simulation/types.rs:10 AnimationPlayer; crates/engine-animation/src/player.rs:31 |
| ani-003 | [Skeletal animation import from DCC files](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim/animation-clips/animations-import). Imports rigs and takes from FBX or modelling-tool files into engine animation assets. | FBX import pipeline | Model Import Settings, Animation tab | partial | glTF/GLB only, no FBX; cubic-spline TRS channels not sampled; only one joint/weight set (4 influences) |
| ani-004 | [Clip splitting and trimming on import](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim/animation-clips/splittinganimations). Cuts one imported timeline into several named clips by frame range. | - | Extracting animation clips | missing | imported takes cannot be cut into named clips |
| ani-005 | [Shared skeleton assets and skeleton editing](https://dev.epicgames.com/documentation/en-us/unreal-engine/skeleton-editor-in-unreal-engine). Lets several meshes share one bone hierarchy and lets users edit it and its sockets. | Skeleton Editor | Avatar asset | partial | skeleton comes from the model asset; no standalone skeleton asset, skeleton editor or named sockets |
| ani-006 | [Virtual bones](https://dev.epicgames.com/documentation/en-us/unreal-engine/virtual-bones-in-unreal-engine). Adds non-skinned helper bones constrained between existing bones, useful as IK or blend references. | Virtual Bones | - | missing | no helper bones |
| ani-007 | [Modular characters and pose copying](https://dev.epicgames.com/documentation/unreal-engine/working-with-modular-characters-in-unreal-engine). Assembles characters from several skinned parts that follow one leader skeleton's pose. | Modular Characters; Copy Pose From Mesh | - | partial | bindings must match the model node count and order; no leader-pose mapping by bone name across part files |
| ani-008 | [Swappable skin weight profiles](https://dev.epicgames.com/documentation/en-us/unreal-engine/skin-weight-profiles-in-unreal-engine). Stores alternate skin weight sets per mesh and switches them at runtime, per LOD. | Skin Weight Profiles | - | missing | no alternate weight sets |
| ani-009 | [In-editor skin weight and skeleton authoring](https://dev.epicgames.com/documentation/en-us/unreal-engine/skeleton-editing-in-unreal-engine). Paints skin weights and creates or adjusts bones inside the editor. | Skeletal Mesh Editor; Skeleton Editing | 2D Skinning Editor (2D only) | missing | no weight painting or bone editing |

## State machines

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-010 | [Visual animation graph](https://dev.epicgames.com/documentation/unreal-engine/animation-blueprint-nodes-in-unreal-engine). A node graph that computes the final pose from clips, blends and procedural nodes each frame. | Animation Blueprint AnimGraph | Animator Controller | present | crates/engine-animation/src/graph/schema.rs:17; crates/engine-project-sim/src/simulation/animation_graph.rs:47; crates/engine-editor/src/portable/graph.rs:18 opens registered graph kinds |
| ani-011 | [Animation state machines](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim/animation-animator-controller/animation-state-machines). Organises animations into states with defaults that the character moves between. | State Machines | Animation State Machines | present | crates/engine-animation/src/graph/schema.rs:88 state_machine; crates/engine-animation/src/graph/runtime.rs:421 machine_pose |
| ani-012 | [Condition-driven transitions with crossfades](https://dev.epicgames.com/documentation/unreal-engine/transition-rules-in-unreal-engine). Switches states when rules or parameters match, blending over a chosen duration and curve. | Transition Rules | Animation Transitions and Parameters | partial | one parameter comparison per transition; linear crossfade only; no exit time, clip-finished, compound conditions, any-state or triggers; target clips not restarted on entry |
| ani-013 | [Nested sub-state machines](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim/animation-animator-controller/animation-state-machines/nested-state-machines). Groups states into child machines to keep large graphs manageable. | State Machines (nested, conduits) | Sub-State Machines | partial | nesting only by wiring nodes in one flat 256-node graph; no sub-graph containers; inactive child machines keep running |
| ani-014 | [Per-state script callbacks](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim/animation-animator-controller/animation-state-machines/state-machine-behaviours). Runs gameplay code when a state is entered, updated or exited. | Anim node functions and state notifies | State Machine Behaviours | missing | no enter/update/exit callbacks or state events |
| ani-015 | [Controller override with swapped clips](https://dev.epicgames.com/documentation/unreal-engine/animation-blueprint-override-in-unreal-engine). Reuses one animation logic graph while replacing its clips for character variants. | Animation Blueprint Override | Animator Override Controller | partial | only native code can rebind clips; AnimationGraphPlayer has no clip override table |
| ani-016 | [Linked modular animation graphs](https://dev.epicgames.com/documentation/unreal-engine/animation-blueprint-linking-in-unreal-engine). Splits logic into sub-graphs that can be linked or swapped at runtime, such as per weapon. | Animation Blueprint Linking; Sub Anim Instances | - | missing | no linked or swappable sub-graphs |
| ani-017 | [Data-driven animation asset selection](https://dev.epicgames.com/documentation/unreal-engine/dynamic-asset-selection-in-unreal-engine). Picks animation assets from rule tables using gameplay context instead of hard-wired graph branches. | Chooser; Dynamic Asset Selection | - | missing | no data-driven clip selection tables |
| ani-018 | [Code-built runtime animation graphs](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim/playables). Creates and rewires mixing graphs from code, playing clips without an authored controller. | - | Playables API | partial | compiled graphs are immutable; no runtime add/rewire; ECS components only take asset ids |
| ani-019 | [State and path solo or mute preview](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim/animation-animator-controller/animation-state-machines/animation-solo-mute). Isolates or disables chosen transitions to test a state machine quickly. | - | Solo and Mute | missing | no solo/mute preview |

## Blending

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-020 | [1D and 2D blend spaces](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim/animation-animator-controller/animation-state-machines/animation-blend-trees/class-blend-tree). Blends clips placed on one or two parameter axes, such as speed and direction. | Blend Spaces | Blend Trees (1D, 2D) | present | crates/engine-animation/src/graph/schema.rs:54,60 blend1d/blend2d; crates/engine-animation/src/graph/blend.rs |
| ani-021 | [Direct weight blending](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim/animation-animator-controller/animation-state-machines/animation-blend-trees/blend-tree-direct-blending). Drives each child animation's weight individually from its own parameter. | Blend Multi nodes | Direct Blend Tree | partial | no direct-blend node with independent per-child weights; chaining multiplies weights |
| ani-022 | [Aim offsets](https://dev.epicgames.com/documentation/unreal-engine/creating-an-aim-offset-in-unreal-engine). Layers additive aim poses over a base animation by yaw and pitch. | Aim Offset | - | missing | no aim offsets (needs additive poses) |
| ani-023 | [Additive animation](https://docs.unity.com/en-us/engine/6000.0/manual/assets-and-media/asset-types/models/importing/class-animation-clip). Applies the difference from a reference pose on top of another animation. | Additive animation and layered blending | Additive layers; Additive Reference Pose | missing | no additive pose node or additive clips |
| ani-024 | [Sync groups and normalised phase matching](https://dev.epicgames.com/documentation/unreal-engine/animation-sync-groups-in-unreal-engine). Keeps blended cycles of different lengths aligned so footfalls stay in step. | Sync Groups and Sync Markers | Blend Tree normalized time; synced layers | missing | blended cycles of different length drift out of phase |
| ani-025 | [Inertialization blending](https://dev.epicgames.com/documentation/unreal-engine/animation-blueprint-blend-nodes-in-unreal-engine). Switches instantly to the new animation and decays the pose offset, avoiding evaluation of both. | Inertialization node | - | missing | only crossfade from a frozen snapshot |
| ani-026 | [Predictive dead blending](https://dev.epicgames.com/documentation/unreal-engine/animation-blueprint-blend-nodes-in-unreal-engine). Extrapolates the outgoing pose and blends it with the incoming animation. | Dead Blending | - | missing | none implemented |
| ani-027 | [Per-bone blend profiles](https://dev.epicgames.com/documentation/unreal-engine/blend-masks-and-blend-profiles-in-unreal-engine). Lets some bones transition faster or with more weight than others. | Blend Profiles | - | missing | no per-bone blend speed or weight |

## Layers

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-028 | [Animation layers with weights](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim/animation-animator-controller/animation-state-machines/animation-layers). Stacks independent animation logic layers combined by override or additive with adjustable weight. | Using Layered Animations | Animation Layers | missing | no animation layers |
| ani-029 | [Bone masks for partial-body animation](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim/avatar-creationand-setup/class-avatar-mask). Restricts an animation or layer to chosen bones, such as upper body only. | Layered Blend per Bone; Blend Masks | Avatar Mask | missing | no masked blending |
| ani-030 | [Cached and snapshot poses](https://dev.epicgames.com/documentation/unreal-engine/animation-pose-snapshot-in-unreal-engine). Saves a computed pose for reuse later or blending from, such as ragdoll recovery. | Pose Snapshot; Cached Pose | - | partial | no named pose snapshot that a graph or game can save and blend from later |

## Montages

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-031 | [Gameplay-triggered montages with sections](https://dev.epicgames.com/documentation/unreal-engine/animation-montage-in-unreal-engine). Plays one-shot actions on demand with named sections that can loop, jump or branch. | Animation Montage | - | missing | no on-demand one-shot actions with sections over a graph |
| ani-032 | [Animation slots](https://dev.epicgames.com/documentation/unreal-engine/animation-slots-in-unreal-engine). Reserves insertion points in the graph where scripted one-shot animations override the pose. | Animation Slots | - | missing | no slot node |
| ani-033 | [Composite sequences](https://dev.epicgames.com/documentation/unreal-engine/animation-composites-in-unreal-engine). Chains several clips into one asset that plays as a single animation. | Animation Composite | Timeline | missing | clips cannot be chained into one asset |

## Events and curves

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-034 | [Timed animation events](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim/animation-clips/animation-events-on-imported-clips). Fires gameplay code, sounds or effects at authored points during playback. | Animation Notifies and Notify States | Animation Events | present | crates/engine-animation/src/clip.rs events_between; crates/engine-project-sim/src/simulation/animation_graph.rs step emits animation.event; simulation/animation.rs step |
| ani-035 | [Named animation curves driving parameters](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim/animation-clips/animation-curves-on-imported-clips). Per-clip float curves drive materials, morphs or graph parameters in sync with playback. | Animation Curves; Curve Driven Animation | Curves on imported clips | missing | clips carry bone TRS tracks and events only |
| ani-036 | [Keyframing arbitrary object properties](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim/animation-clips/animation-editor-guide). Animates transforms, component fields, lights or material values, not only bones. | Sequencer property tracks | Animation window | partial | cannot key arbitrary component fields, lights or material values |
| ani-037 | [Procedural clip processing modifiers](https://dev.epicgames.com/documentation/unreal-engine/animation-modifiers-in-unreal-engine). Runs scripts over clips to generate curves, notifies or markers in bulk. | Animation Modifiers | - | missing | no clip processing scripts |
| ani-038 | [Animation mirroring](https://dev.epicgames.com/documentation/unreal-engine/mirroring-animation-in-unreal-engine). Flips an animation left to right using bone mapping, avoiding authoring both sides. | Mirroring Animation (Mirror Data Table) | Humanoid Mirror clip option | missing | no mirroring |

## Motion matching

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-039 | [Motion matching](https://dev.epicgames.com/documentation/unreal-engine/motion-matching-in-unreal-engine). Continuously searches a pose database for the frame best matching current pose and intended trajectory. | Motion Matching (Pose Search plugin) | - | missing | no motion matching |
| ani-040 | [Configurable pose search schema and cost biases](https://dev.epicgames.com/documentation/unreal-engine/motion-matching-in-unreal-engine). Chooses matched features, weights, normalisation and cost biases for database searches. | Pose Search Schema and Database | - | missing | no pose search database |
| ani-041 | [Trajectory and pose history prediction](https://dev.epicgames.com/documentation/unreal-engine/motion-matching-in-unreal-engine). Records past bone states and predicts future movement to form the search query. | Pose History node; Character Trajectory | - | missing | no trajectory or pose history |

## Locomotion

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-042 | [Motion warping to targets](https://dev.epicgames.com/documentation/en-us/unreal-engine/motion-warping-in-unreal-engine). Adjusts root motion during marked windows so actions land on runtime targets. | Motion Warping | Target Matching | missing | none; needs root motion first |
| ani-043 | [Stride and orientation warping](https://dev.epicgames.com/documentation/en-us/unreal-engine/pose-warping-in-unreal-engine). Warps leg stride length and facing so clips match actual movement speed and direction. | Pose Warping (Animation Warping plugin) | - | missing | no stride or orientation warping |
| ani-044 | [Distance matching](https://dev.epicgames.com/documentation/unreal-engine/locomotion-in-unreal-engine). Advances start, stop and landing clips by travelled distance rather than time. | Distance Matching (Animation Locomotion Library) | - | missing | clips advance by time only |

## Root motion

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-045 | [Root motion extraction](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim/avatar-creationand-setup/root-motion). Moves the character object from the animated root's displacement instead of code velocity. | Root Motion | Apply Root Motion | missing | clips cannot move the entity or character controller from root displacement |
| ani-046 | [Scripted root motion handling](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim/avatar-creationand-setup/scripting-root-motion). Lets gameplay code intercept and modify animation-derived movement before applying it. | Root motion modifiers | OnAnimatorMove | missing | depends on root motion extraction |
| ani-047 | [Per-axis root motion baking](https://docs.unity.com/en-us/engine/6000.0/manual/assets-and-media/asset-types/models/importing/class-animation-clip). Chooses per rotation and position axis whether motion stays in the pose or moves the object. | Root Motion Root Lock settings | Bake Into Pose | missing | depends on root motion extraction |

## IK

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-048 | [Two-bone limb IK](https://dev.epicgames.com/documentation/en-us/unreal-engine/animation-blueprint-two-bone-ik-in-unreal-engine). Solves a three-joint limb to reach a target with a controllable bend direction. | Two Bone IK | Two Bone IK Constraint | present | crates/engine-animation/src/ik.rs TwoBone::solve with pole and bend limits; crates/engine-animation/src/graph/schema.rs:68 |
| ani-049 | [Iterative chain IK (FABRIK, CCD)](https://dev.epicgames.com/documentation/en-us/unreal-engine/fabrik-animation-blueprint-in-unreal-engine). Solves long bone chains toward a target with iterative solvers. | FABRIK; CCDIK | Chain IK Constraint | missing | only two-bone IK |
| ani-050 | [Full-body multi-goal IK](https://dev.epicgames.com/documentation/en-us/unreal-engine/control-rig-full-body-ik-in-unreal-engine). Solves several effectors across the whole body with per-bone stiffness and limits. | Full Body IK | Humanoid IK goals (limbs and look only) | missing | no full-body solver |
| ani-051 | [Built-in humanoid hand, foot and look IK](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim/avatar-creationand-setup/inverse-kinematics). Sets hand, foot, hint and gaze goals on standard humanoid rigs from script. | - | Animator IK Pass, OnAnimatorIK | partial | no humanoid definition, hand/foot rotation goals, foot grounding or gaze goal |
| ani-052 | [Look-at and aim constraints](https://docs.unity3d.com/Packages/com.unity.animation.rigging@1.3/manual/constraints/MultiAimConstraint.html). Rotates bones such as head or weapon to track one or more targets with weights and limits. | Look At node | Multi-Aim Constraint | missing | no head or weapon tracking |
| ani-053 | [Spline IK](https://dev.epicgames.com/documentation/unreal-engine/node-reference/ControlRig). Fits a bone chain such as a spine or tail along a controllable spline. | Spline IK; Control Rig spline rigging | - | missing | no spline IK |
| ani-054 | [Reusable IK rig assets with solver stacks](https://dev.epicgames.com/documentation/en-us/unreal-engine/ik-rig-in-unreal-engine). Defines goals and stacked solvers on a skeleton once for gameplay and retargeting. | IK Rig | Animation Rigging rigs | partial | no reusable IK rig asset shared by gameplay and retargeting; one solver type |

## Rigging

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-055 | [Runtime constraint rigs](https://docs.unity3d.com/Packages/com.unity.animation.rigging@1.3/manual/ConstraintComponents.html). Layers weighted procedural constraints over animation at runtime without code. | Control Rig | Animation Rigging package | partial | no aim, twist, chain or parent constraint types |
| ani-056 | [In-engine animator control rigs](https://dev.epicgames.com/documentation/en-us/unreal-engine/control-rig-in-unreal-engine). Builds animator-facing controls and solve graphs so characters can be posed inside the engine. | Control Rig | - | missing | no animator-facing controls |
| ani-057 | [Forward and backward solve rigs](https://dev.epicgames.com/documentation/unreal-engine/control-rig-forwards-solve-and-backwards-solve-in-unreal-engine). Drives bones from controls, or derives controls from existing animation for editing. | Control Rig Forwards and Backwards Solve | Bidirectional Motion Transfer | missing | no forward/backward solve rigs |
| ani-058 | [Modular auto-rigging](https://dev.epicgames.com/documentation/en-us/unreal-engine/control-rig-in-unreal-engine). Assembles a rig from reusable limb and spine modules instead of building graphs by hand. | Modular Control Rig | - | missing | no auto-rigging |
| ani-059 | [Automatic FK control rig](https://dev.epicgames.com/documentation/en-us/unreal-engine/fk-control-rig-in-unreal-engine). Generates forward-kinematic controls for any skeleton to edit animation without authoring a rig. | FK Control Rig | - | missing | no pose editing in editor |
| ani-060 | [Parent, position and rotation constraints](https://dev.epicgames.com/documentation/en-us/unreal-engine/animation-constraint-tools-in-unreal-engine). Attaches or blends an object's transform to one or several weighted sources. | Animation Constraint Tools | Multi-Parent, Multi-Position, Multi-Rotation Constraints | partial | single hard parent only; no weighted multi-source position/rotation constraints |
| ani-061 | [Twist bone correction](https://docs.unity3d.com/Packages/com.unity.animation.rigging@1.3/manual/constraints/TwistCorrection.html). Distributes wrist or shoulder roll across twist bones to prevent mesh collapse. | Control Rig twist nodes | Twist Correction; Twist Chain Constraint | missing | no twist distribution |

## Authoring

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-062 | [Layered keyframe editing on a timeline](https://dev.epicgames.com/documentation/unreal-engine/animating-with-control-rig-in-unreal-engine). Edits character animation non-destructively in additive or override layers over existing clips. | Sequencer layered Control Rig; Animation Layers | Timeline Override Tracks | missing | no timeline animation editing |
| ani-063 | [Cinematic animation sequencing](https://docs.unity3d.com/Packages/com.unity.timeline@1.8/manual/index.html). Arranges and blends character clips with cameras and audio on a multi-track timeline. | Sequencer | Timeline | partial | no skeletal clip or audio tracks, no clip blending, no timeline editor UI; sequences cannot write animation-owned bones |
| ani-064 | [Baking and recording animation to clips](https://docs.unity3d.com/Packages/com.unity.formats.fbx@5.1/manual/record-in-play-mode.html). Captures runtime, rig or simulation results into new keyframed clips. | Bake To Control Rig; Take Recorder | Unity Recorder; FBX Recorder | missing | no recording of runtime poses to clips |
| ani-065 | [Animation export to interchange files](https://docs.unity3d.com/Packages/com.unity.formats.fbx@5.1/manual/export.html). Writes engine animation and models back out to FBX for external tools. | FBX export | FBX Exporter package | missing | no model or animation export |

## Retargeting

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-066 | [Cross-skeleton animation retargeting](https://dev.epicgames.com/documentation/unreal-engine/ik-rig-animation-retargeting-in-unreal-engine). Reuses animations on characters with different proportions, bone names or counts. | IK Retargeter | Humanoid retargeting | present | crates/engine-animation/src/retarget.rs RetargetDefinition/RetargetMap (up to 128 mappings, rotation plus scaled root translation); graph/schema.rs:35 retarget_clip |
| ani-067 | [Standard humanoid rig mapping and muscle limits](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim/avatar-creationand-setup). Maps bones to a canonical humanoid definition with per-joint range limits. | Retarget Chains | Humanoid Avatar, Muscle Settings | missing | no canonical humanoid rig or muscle limits |
| ani-068 | [Automatic retarget setup](https://dev.epicgames.com/documentation/unreal-engine/auto-retargeting-in-unreal-engine). Generates chain mappings and retarget poses from a skeleton with little manual work. | Auto Retargeting | Automatic Avatar mapping | missing | mappings and bases are hand-authored by joint index |
| ani-069 | [Runtime retargeting](https://dev.epicgames.com/documentation/unreal-engine/runtime-ik-retargeting-in-unreal-engine). Retargets live poses between characters during gameplay without baking assets. | Runtime IK Retargeting | Humanoid runtime retargeting | present | crates/engine-animation/src/graph/runtime.rs node_pose RetargetClip arm; public RetargetMap::apply in crates/engine-animation/src/retarget.rs |
| ani-070 | [Retarget foot planting and contact fixes](https://dev.epicgames.com/documentation/en-us/unreal-engine/fix-foot-sliding-with-ik-retargeter-in-unreal-engine). Reduces foot sliding after retargeting using IK goals, speed planting and stride adjustment. | Retarget op stack (Speed Planting, Stride Warping) | Foot IK | missing | only manual IK nodes after retarget_clip; no contact handling |

## Morphs and poses

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-072 | [Pose assets driven by curves](https://dev.epicgames.com/documentation/unreal-engine/animation-pose-assets-in-unreal-engine). Stores named poses blended by weights, often to drive facial or corrective shapes. | Animation Pose Assets | - | missing | morph weights are index arrays only |
| ani-073 | [Script access to morph delta buffers](https://docs.unity.com/en-us/engine/6000.5/script-reference/unityengine/mesh/getblendshapebuffer). Exposes blend shape deltas as GPU buffers for custom compute deformation. | Deformer Graph Morph Target data | Mesh.GetBlendShapeBuffer | partial | deltas not exposed as GPU buffers; morphs applied on CPU before skinning |

## Facial and digital humans

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-074 | [High-fidelity digital human creation](https://dev.epicgames.com/documentation/metahuman/metahuman-documentation). Creates fully rigged photoreal characters with face and body rigs ready to animate. | MetaHuman | - | not-applicable | searched: metahuman/digital human; hosted character-creation service and asset library, not a runtime capability |
| ani-076 | [Audio-driven facial animation](https://dev.epicgames.com/documentation/en-us/metahuman/audio-driven-animation). Generates lip sync and expressions from speech audio, offline or in real time. | MetaHuman Audio Driven Animation | - | missing | no audio-driven face animation |
| ani-077 | [Live mobile face tracking](https://dev.epicgames.com/documentation/unreal-engine/recording-face-animation-on-ios-device-in-unreal-engine). Streams ARKit blendshapes and head rotation from a phone onto a character and records takes. | Live Link Face | Live Capture (ARKit Face) | missing | no phone face tracking |
| ani-078 | [Facial animation sharing across characters](https://dev.epicgames.com/documentation/unreal-engine/facial-animation-sharing-in-unreal-engine). Applies one set of facial curves or poses to differently shaped faces. | Facial Animation Sharing | - | missing | weights are not shareable by name across faces |

## Motion capture

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-079 | [Live motion capture streaming](https://dev.epicgames.com/documentation/unreal-engine/using-live-link-data-in-unreal-engine). Streams skeleton, camera and prop data from capture or DCC tools into the engine. | Live Link; Live Link Hub; Mocap Manager | Live Capture | missing | no streaming from capture or DCC tools |

## Deformers

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-080 | [GPU compute deformer graphs](https://dev.epicgames.com/documentation/unreal-engine/deformer-graph-in-unreal-engine). Authors custom mesh deformation and skinning as GPU compute graphs with custom kernels. | Deformer Graph | Entities Graphics compute deformation | partial | native code can only replace the whole skinning backend; no deformer graph or per-mesh custom kernels; results read back to a CPU mesh |
| ani-081 | [Machine-learned mesh deformers](https://dev.epicgames.com/documentation/unreal-engine/ml-deformer-framework-in-unreal-engine). Trains a model to approximate offline muscle, flesh or cloth deformation at runtime. | ML Deformer Framework | - | missing | no ML deformers |
| ani-082 | [Recomputed normals and tangents after deformation](https://dev.epicgames.com/documentation/unreal-engine/deformer-graph-in-unreal-engine). Rebuilds shading vectors on deformed meshes so morphs and deformers light correctly. | GPU Skin Cache Recompute Tangents | - | partial | no geometric normal recomputation when morph targets lack normal deltas or a custom deformer moves vertices |
| ani-083 | [Baked vertex cache playback](https://docs.unity3d.com/Packages/com.unity.formats.alembic@2.5/manual/index.html). Plays per-vertex animation baked in other tools, such as simulations, from cache files. | Geometry Cache (Alembic) | Alembic for Unity | missing | no baked per-vertex animation playback |
| ani-084 | [Vertex animation textures for crowds or props](https://dev.epicgames.com/documentation/unreal-engine/vertex-animation-tool-in-unreal-engine). Bakes animation into textures or UVs and replays it in the vertex shader without bones. | Vertex Animation Tool | - | missing | no VAT baking or playback; only hand-written custom WGSL vertex stages |

## Procedural

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-085 | [Physics-driven bone jiggle](https://docs.unity3d.com/Packages/com.unity.animation.rigging@1.3/manual/constraints/DampedTransform.html). Simulates secondary motion on chosen bones such as pouches or hair chains. | AnimDynamics; Rigid Body node | Damped Transform | partial | a motor-driven ragdoll over selected bones works, but no lightweight jiggle chain solver (stiffness/damping/gravity); rigid-body cost, 64 bones |
| ani-086 | [Spring and trail bone controllers](https://dev.epicgames.com/documentation/en-us/unreal-engine/animation-blueprint-trail-controller-in-unreal-engine). Makes bones lag, overshoot and follow through with simple spring behaviour. | Spring Controller; Trail Controller | Damped Transform | missing | no spring or trail follow-through |
| ani-087 | [Physical animation and ragdoll blending](https://dev.epicgames.com/documentation/unreal-engine/physics-driven-animation-in-unreal-engine). Blends simulated physics bodies with animation so characters react physically yet follow poses. | Physics-Based Animation; Physical Animation | Ragdoll Wizard | present | crates/engine-project-sim/src/simulation/physics/ragdoll/mod.rs:1; ragdoll/api.rs:139,153,164,229 |
| ani-088 | [Direct bone transform override](https://docs.unity3d.com/Packages/com.unity.animation.rigging@1.3/manual/constraints/OverrideTransform.html). Sets, copies or offsets individual bone transforms procedurally on top of animation. | Transform (Modify) Bone; Copy Bone | Override Transform; Blend Constraint | partial | no declarative set/offset/copy bone node; the animation stage overwrites bones each tick and skins in the same step |
| ani-089 | [Custom animation jobs or nodes in code](https://docs.unity3d.com/Packages/com.unity.animation.rigging@1.3/manual/ConstraintComponents.html). Lets programmers insert their own threaded pose processing into the animation pipeline. | Custom AnimGraph nodes | C# Animation Jobs | missing | no user pose nodes or jobs in the pipeline |

## Compression

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-090 | [Keyframe reduction with error thresholds](https://docs.unity.com/en-us/engine/6000.0/manual/assets-and-media/asset-types/models/importing/class-animation-clip). Removes redundant keys within position, rotation and scale error tolerances. | Bone Compression Settings | Anim. Compression (Keyframe Reduction, Optimal) | missing | keys are stored as authored |
| ani-091 | [Selectable and custom compression codecs](https://dev.epicgames.com/documentation/unreal-engine/animation-compression-codec-reference-in-unreal-engine). Chooses per asset which codec encodes bone tracks and curves. | Animation Compression Codecs (ACL) | - | missing | uncompressed f32 keys in JSON clip assets |
| ani-092 | [Curve compression](https://dev.epicgames.com/documentation/unreal-engine/animation-compression-in-unreal-engine). Compresses float animation curves separately from bone tracks with its own error limit. | Curve Compression Settings | Constant, dense and stream curve storage | missing | no float curves at all |

## Performance

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-093 | [Multithreaded animation evaluation](https://dev.epicgames.com/documentation/unreal-engine/animation-optimization-in-unreal-engine). Updates animation graphs and poses on worker threads. | Thread Safe Update Animation; Fast Path | Mecanim multithreaded evaluation | missing | graph, pose and skin evaluation are single-threaded |
| ani-094 | [Visibility culling and reduced update rates](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim/class-animator). Skips or throttles animation for offscreen or distant characters. | Update Rate Optimizations | Animator Culling Mode | partial | no offscreen culling or reduced update rate for animation; players and skins evaluate every tick |
| ani-095 | [Animation time budgeting](https://dev.epicgames.com/documentation/unreal-engine/animation-budget-allocator-in-unreal-engine). Caps total animation cost by dynamically throttling less significant characters. | Animation Budget Allocator | - | missing | no animation time budget |
| ani-096 | [Pose sharing for crowds](https://dev.epicgames.com/documentation/unreal-engine/animation-sharing-plugin-in-unreal-engine). Evaluates a few animation instances and reuses their poses across many characters. | Animation Sharing Plugin | - | missing | each character evaluates its own pose |
| ani-097 | [Animation update timing modes](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-mecanim/class-animator). Ticks animation with rendering frames, the physics step or unscaled time. | Component tick settings | Animator Update Mode | partial | no per-animator choice of render, fixed physics or unscaled time |

## Debugging

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-098 | [Live graph debugging and pose watching](https://dev.epicgames.com/documentation/unreal-engine/animation-blueprint-nodes-in-unreal-engine). Shows active states, weights and intermediate poses while the game runs. | Pose Watch | Animator window | missing | no live state, weight or pose visualisation |
| ani-099 | [Recorded rewind debugging of animation](https://dev.epicgames.com/documentation/unreal-engine/animation-rewind-debugger-in-unreal-engine). Records play sessions and scrubs back to inspect pose choices, notifies and variables. | Rewind Debugger; Animation Insights | - | missing | no recorded animation debugging |

## 2D

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-100 | [Sprite flipbook animation](https://dev.epicgames.com/documentation/unreal-engine/paper-2d-overview-in-unreal-engine). Plays a sequence of sprite frames at a set rate for frame-by-frame animation. | Paper 2D Flipbooks | Sprite animation clips | present | crates/engine-project-core/src/schema/components/sprite.rs:39-45 SpriteRenderer frames/fps/loop; crates/engine-project/src/runtime/render.rs:246; engine-project-core/src/runtime/resources.rs:95 SpriteFrame |
| ani-102 | [2D skeletal rigging and skinning](https://docs.unity3d.com/Packages/com.unity.2d.animation@10.1/manual/SkinningEditor.html). Adds bones and vertex weights to sprites so artwork deforms smoothly. | - | 2D Animation: Skinning Editor, Sprite Skin | missing | sprites are rigid quads |
| ani-103 | [2D inverse kinematics](https://docs.unity3d.com/Packages/com.unity.2d.animation@10.1/manual/2DIK.html). Solves 2D bone chains toward targets for limbs on rigged sprites. | - | 2D IK | missing | no IK for sprite bone chains (graph IK needs a model-asset rig) |
| ani-104 | [Sprite swapping libraries](https://docs.unity3d.com/Packages/com.unity.2d.animation@10.1/manual/SpriteSwapIntro.html). Swaps sprite parts or whole skins by category and label while keeping the same animation. | - | Sprite Swap: Sprite Library, Sprite Resolver | partial | no category/label sprite library or multi-part skin swap |
| ani-105 | [Layered artwork character import](https://docs.unity3d.com/Packages/com.unity.2d.animation@10.1/manual/PreparingArtwork.html). Builds a rig-ready sprite hierarchy from a layered image document. | - | PSD Importer | missing | no layered image import |
| ani-106 | [Pixel art animation file import](https://docs.unity3d.com/6000.0/Documentation/Manual/com.unity.2d.aseprite.html). Imports Aseprite files with frames and layers directly into sprites and clips. | - | 2D Aseprite Importer | missing | no Aseprite import |

## Legacy

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-107 | [Simple clip player without a state machine](https://docs.unity.com/en-us/engine/6000.0/manual/animation-section/animation-legacy). Plays and crossfades clips from code without building a graph. | Play Animation single-node mode | Legacy Animation component | partial | crossfade duration on AnimationPlayer clip changes; stable authored rest pose across clip switches |

## Framework

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-108 | [Next-generation data-oriented animation framework](https://dev.epicgames.com/documentation/en-us/unreal-engine/API/PluginIndex/UAF). A new modular, high-throughput animation runtime intended to succeed visual animation graphs. | Unreal Animation Framework (UAF) | - | not-applicable | searched: data-oriented animation framework; names a vendor successor runtime, not a user-facing capability |

## Added in review

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| ani-109 | [Runtime customizable character generation](https://www.unrealengine.com/news/mutable-sample-for-runtime-character-customization-now-updated-for-ue-5-8). Generates character meshes, textures and morphs from parameters at runtime, merging parts into optimised skeletal meshes. | Mutable (Customizable Object); Skeletal Mesh Merging | - | missing | Runtime part merging into skeletal meshes and parameter-driven mesh, texture and morph generation (morph weights alone exist, docs/animation-morph.md) |
| ani-110 | [Strand-based hair and fur grooms](https://dev.epicgames.com/documentation/en-us/unreal-engine/groom-strands-in-unreal-engine). Imports, simulates and renders strand hair bound to a deforming character mesh. A search of the engine for groom or strand found nothing. | Groom (Hair Strands) | - | missing | Strand groom import, simulation, rendering and skin binding |
| ani-111 | [Skeletal mesh LODs with bone reduction](https://dev.epicgames.com/documentation/unreal-engine/skeletal-mesh-lods-in-unreal-engine). Drops bones and skin influences at lower levels of detail to cut animation and skinning cost. The engine has only a native region-mesh LOD API (region_lod.rs), with no bone reduction. | Skeletal Mesh LODs and Bone Reduction | - | partial | Only native opt-in mesh-resolution LOD per skinned region. No bone or influence reduction and no authored or imported skeletal LOD chain. |
| ani-112 | [Procedural foot placement on uneven ground](https://dev.epicgames.com/documentation/en-us/unreal-engine/python-api/class/AnimNode_FootPlacement?application_version=5.2). Traces the ground and adjusts pelvis and legs, with foot locking, so feet plant on slopes and stairs. No engine code found. | Foot Placement node; Leg IK | - | missing | No ground tracing, pelvis adjustment or foot locking. Game code would have to build it on two-bone IK and raycasts. |
| ani-113 | [Paired contextual animations](https://dev.epicgames.com/documentation/unreal-engine/API/Plugins/ContextualAnimation/FContextualAnimSet). Aligns and synchronises two or more actors playing authored interaction animations such as takedowns or door use. | Contextual Animation plugin | - | missing | Multi-actor alignment and synchronised playback of authored interactions |
| ani-114 | [Animation asset editor with preview, curves and event authoring](https://dev.epicgames.com/documentation/en-us/unreal-engine/animation-sequence-editor?application_version=4.27). Opens a clip on a preview mesh to scrub it and author events, sync markers and curves. The engine editor opens graphs, but no clip editor was found. | Animation Sequence Editor (Persona) | Animation window and Model Import Animation tab preview | missing | Clip editor with preview mesh, scrubbing, and authoring of events, sync markers and curves |
| ani-115 | [Per-frame flipbook durations](https://docs.unrealengine.com/5.0/en-US/PythonAPI/class/PaperFlipbook.html). Holds individual sprite frames for different lengths of time. SpriteRenderer has a single frames_per_second (crates/engine-project-core/src/schema/components/sprite.rs:39-45). | Paper 2D Flipbook key frame run | Sprite keyframes at arbitrary times in Animation clips | missing | No per-frame duration list for sprite animation. |
| ani-116 | [Instanced skeletal mesh animation for crowds](https://forums.unrealengine.com/t/animbank-and-instanced-skinned-mesh-component/2734825). Draws very large numbers of animated characters through GPU instancing from baked animation banks, without a per-actor skinned mesh. | Instanced Skinned Mesh Component with AnimBank | - | missing | No baked animation banks or instanced skeletal drawing. Every character is skinned separately. |
| ani-117 | [Rig transform hierarchy stripping](https://docs.unity3d.com/6000.2/Documentation/ScriptReference/ModelImporter-optimizeGameObjects.html). Removes bone scene objects from an imported character and exposes only selected bones, to cut transform update cost. The engine writes every bound bone as an entity Transform. | - | Optimize Game Objects (ModelImporter.optimizeGameObjects) | missing | Stripping bone entities and exposing only chosen bones |

## Only in Farwake

Capabilities found in the source that the lists above do not name.

| Feature | Evidence |
| --- | --- |
| Deformation motion history. Keeps the previous skinned or morphed mesh per binding so motion passes and temporal upscaling see vertex motion. | crates/engine-project-sim/src/simulation/skin_compute.rs PoseCache/PreviousSkin; simulation/skinning.rs evaluate |
| Regional skinned mesh LOD with shared vertex budget. One actor split into regions with coarse, medium and fine skinned levels chosen by distance and downgraded to fit a vertex budget. | crates/engine-project-sim/src/simulation/region_lod.rs:18,81,126 |
| Ragdoll gameplay controls and auto-build. Per-bone impulses, hit reactions, state readouts and generating a ragdoll from a bone hierarchy. | crates/engine-project-sim/src/simulation/physics/ragdoll/api.rs:207,229,277,345 |
| Pose-authority conflict rejection. Rejects two animations, or animation with physics, navigation or a sequence, writing the same entity. | crates/engine-project-sim/src/simulation/mod.rs claim_animation_targets; crates/engine-project-world/src/sequencer/authority.rs pose_authority |
| Deterministic timeline playback with seek and reverse event policy. Sequences play in either direction, seek with a chosen marker policy and restore captured values on stop. | crates/engine-sequencer/src/clock.rs:32,138; crates/engine-project-world/src/sequencer.rs:25 |
| UI transitions and keyframe animation. Theme-authored eased transitions and keyframe timelines for UI style properties. | crates/engine-project-core/src/ui_tree/animation.rs:25,237,315 |
| Cubic-spline morph weight sampling. Morph weight channels support step, linear and cubic-spline interpolation. | crates/engine-project-sim/src/simulation/morph.rs sample() |
| Automatic animated prefab from glTF import. Model import generates clip assets, SkinBinding, MorphWeights and an AnimationPlayer on the prefab. | crates/engine-project-core/src/model_import/generate.rs:104,106,329,342 |
