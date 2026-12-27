# Physics

[All areas](README.md)

## rigid bodies

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| phy-001 | [Dynamic rigid body simulation](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/rigidbody/class-rigidbody). Bodies move under mass, gravity, forces and collisions. | Chaos rigid body dynamics | Rigidbody (PhysX) | present | crates/engine-project-core/src/simulation/physics/types.rs:8; crates/engine-physics/src/world.rs:519; crates/engine-project-sim/src/simulation/physics/bodies.rs:371 |
| phy-002 | [Kinematic bodies](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/collision-section/collider-types-introduction). Script or animation moves a body that pushes others but ignores forces itself. | Physics Type: Kinematic | Rigidbody Is Kinematic | present | crates/engine-physics/src/world.rs:496 (set_kinematic_target); crates/engine-project-sim/src/simulation/physics/bodies.rs:542 |
| phy-003 | [Static colliders](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/collision-section/collider-types-introduction). Immovable level geometry collides with moving bodies without being simulated itself. | World Static collision | Static collider | present | crates/engine-project-core/src/simulation/physics/types.rs:8 (Motion::Fixed); crates/engine-project-sim/src/simulation/physics/bodies.rs:371 |
| phy-004 | [Mass, centre of mass and inertia overrides](https://dev.epicgames.com/documentation/en-us/unreal-engine/physics-bodies-reference-for-unreal-engine). Developers can override computed mass, centre of mass and inertia tensor per body. | Mass, COM Offset, Inertia Tensor Scale | Automatic Center Of Mass / Tensor overrides | partial | No mass, centre-of-mass or inertia override on rigid bodies; only density changes mass (ragdoll bones alone accept mass). |
| phy-005 | [Linear and angular damping](https://dev.epicgames.com/documentation/en-us/unreal-engine/physics-constraints-in-unreal-engine). Per-body damping decays velocity to mimic drag and settle motion. | Physics Damping | Linear/Angular Damping | missing | No per-body linear or angular damping. |
| phy-006 | [Axis locking](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/rigidbody/class-rigidbody). Selected translation or rotation axes can be frozen, including planar-only simulation. | Degrees of freedom plane locks | Rigidbody Constraints | missing | No translation or rotation axis locks, including planar lock in 3D. |
| phy-007 | [Body sleeping and wake events](https://dev.epicgames.com/documentation/en-us/unreal-engine/physics-bodies-reference-for-unreal-engine). Resting bodies stop simulating until disturbed, with configurable thresholds. | Sleep Family, Generate Wake Events | Sleep Threshold | partial | Automatic sleep only: no sleep or wake events, thresholds, never-sleep setting or ECS-level sleep API. |
| phy-008 | [Render interpolation of physics bodies](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/rigidbody/class-rigidbody). Body transforms are interpolated or extrapolated so fixed-step motion looks smooth. | - | Rigidbody Interpolate/Extrapolate | present | crates/engine-project-core/src/simulation/physics/settings.rs:50; crates/engine-project-sim/src/simulation/physics/stepping.rs:139 |
| phy-009 | [Constant and thruster forces](https://dev.epicgames.com/documentation/en-us/unreal-engine/physics-components-in-unreal-engine). A component applies continuous force or torque to a body without custom code. | Physics Thruster Component | Constant Force | missing | No constant force or torque component and no public force API (impulses only). |
| phy-010 | [Radial force and explosion impulses](https://dev.epicgames.com/documentation/en-us/unreal-engine/physics-components-in-unreal-engine). An emitter pushes nearby physics and destructible objects with a radial force or impulse. | Radial Force Component | Point Effector 2D | missing | No radial force or explosion impulse emitter. |
| phy-011 | [Physics grab handle](https://dev.epicgames.com/documentation/en-us/unreal-engine/physics-components-in-unreal-engine). Objects can be picked up, dragged and dropped while still simulating. | Physics Handle Component | Target Joint 2D | missing | No grab/drag handle; a game must build it from joints or pose writes. |
| phy-012 | [Region-based physics fields](https://dev.epicgames.com/documentation/en-us/unreal-engine/overview-of-physics-fields-in-unreal-engine). Shaped fields apply forces, strain, anchoring or disabling to anything inside a region. | Physics Fields | - | missing | No region fields for force, strain, anchoring or disabling. |

## simulation

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| phy-013 | [Gravity configuration](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-settings-reference/comp-manager-group/class-physics-manager). World gravity is configurable, and bodies can opt out of it. | Default Gravity Z, Enable Gravity | Gravity, Use Gravity | partial | Rigid bodies cannot opt out of or scale gravity. |
| phy-014 | [Physics substepping and fixed timestep](https://dev.epicgames.com/documentation/en-us/unreal-engine/physics-substepping-in-unreal-engine). Physics runs several smaller steps per frame for stability, independent of frame rate. | Physics Sub-Stepping | Fixed timestep; 2D sub-stepping | present | crates/engine-project-core/src/simulation/physics/settings.rs:81; crates/engine-project-sim/src/simulation/physics/stepping.rs:79 |
| phy-015 | [Asynchronous fixed-tick physics](https://dev.epicgames.com/documentation/en-us/unreal-engine/physics-settings-in-the-unreal-engine-project-settings). Physics runs at a fixed rate on its own tick, decoupled from the game thread. | Async Physics Tick | - | partial | Fixed rate is independent of frame rate but not of the game thread. |
| phy-016 | [Manual simulation stepping](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-settings-reference/comp-manager-group/class-physics-manager). Game code decides when physics advances and by how much. | - | Physics.Simulate, Script simulation mode | partial | Manual stepping works only on a raw engine_physics World the game builds itself. I found no manual simulation mode or public step call for the scene's ECS-authored physics. |
| phy-017 | [Multiple independent physics worlds](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/physics-multi-scene). Separate physics scenes simulate in isolation, for prediction, previews or filtering. | - | Multi-scene physics | present | crates/engine/src/lib.rs:137; crates/engine-physics/src/lib.rs (independent World2D/World3D values) |
| phy-018 | [Solver iteration tuning](https://dev.epicgames.com/documentation/en-us/unreal-engine/physics-settings-in-the-unreal-engine-project-settings). Position and velocity iteration counts trade CPU cost against stiffness and stability. | Solver/Pushout/Joint Iterations | Solver Iterations | present | crates/engine-project-core/src/simulation/physics/settings.rs:70; crates/engine-physics/src/world.rs:403,353 |
| phy-019 | [Selectable solver algorithm](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-settings-reference/comp-manager-group/class-physics-manager). Projects can choose between projected and temporal Gauss-Seidel constraint solvers. | - | Solver Type PGS/TGS | missing | No choice of projected versus temporal Gauss-Seidel. |
| phy-020 | [Multithreaded physics](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-settings-reference/comp-manager-group/class-physics2dsettings). Simulation work is spread over worker threads or a dedicated physics thread. | Chaos threading model | Physics 2D multithreading; Job System | missing | Physics, cloth and fluids are single threaded. |
| phy-021 | [Broadphase algorithm selection](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-settings-reference/comp-manager-group/class-physics-manager). Developers choose how candidate collision pairs are pruned for their world layout. | - | Broadphase Type | missing | No broadphase selection. |
| phy-022 | [Data-oriented physics engine](https://docs.unity3d.com/Packages/com.unity.physics@1.3/manual/concepts-simulation.html). A stateless ECS physics engine simulates and queries entity data. | - | Unity Physics package | partial | ECS-authored, but the backend is stateful Rapier, not a stateless engine over entity data. |
| phy-023 | [Swappable Havok backend](https://docs.unity3d.com/Packages/com.havok.physics@1.3/manual/index.html). A commercial solver replaces the default ECS physics without changing content. | - | Havok Physics for Unity | not-applicable | Vendor backend. |

## colliders

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| phy-024 | [Primitive collision shapes](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/collision-section/collider-shapes). Box, sphere and capsule shapes give cheap collision volumes. | Box/Sphere/Capsule elements | Box/Sphere/Capsule Collider | present | crates/engine-physics/src/dim3.rs:106,184-196; crates/engine-project-core/src/simulation/physics/types.rs:30 |
| phy-025 | [Tapered capsule shapes](https://dev.epicgames.com/documentation/en-us/unreal-engine/physics-bodies-reference-for-unreal-engine). Capsules with different end radii fit limbs and cloth collision closely. | Tapered Capsule | Cloth conical capsule | missing | No tapered capsule shape. |
| phy-026 | [Convex hull colliders](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/collision-section/collider-shapes/mesh-colliders/class-mesh-collider). Convex hulls from mesh geometry allow moving bodies with non-primitive shapes. | Convex Elements | Convex Mesh Collider | present | crates/engine-physics/src/dim3.rs:132,197 (ConvexHull) |
| phy-027 | [Triangle mesh collision](https://dev.epicgames.com/documentation/en-us/unreal-engine/simple-versus-complex-collision-in-unreal-engine). Exact mesh triangles serve as collision, mainly for static geometry. | Use Complex Collision As Simple | Mesh Collider | present | crates/engine-physics/src/dim3.rs:137; crates/engine-project-core/src/simulation/physics/types.rs:267 (inline vertices/indices) |
| phy-028 | [Dual simple and complex collision](https://dev.epicgames.com/documentation/en-us/unreal-engine/simple-versus-complex-collision-in-unreal-engine). One object keeps a cheap shape and a per-triangle shape, chosen per query. | Simple And Complex collision | - | missing | No simple-plus-complex shape per object selectable per query. |
| phy-029 | [Collision mesh cooking options](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/collision-section/collider-shapes/mesh-colliders/class-mesh-collider). Collision meshes are preprocessed, welded and cleaned, offline or at runtime. | Cooked Collision Data | Mesh Cooking Options, Physics.BakeMesh | missing | No collision cooking, welding, convex decomposition or colliders generated from imported model meshes. |
| phy-030 | [Compound colliders](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/collision-section/collider-shapes/compound-colliders). Several shapes combine into one rigid body with a single centre of mass. | Physics body with multiple primitives | Compound collider | present | crates/engine-physics/src/dim3.rs:161 (Compound) |
| phy-031 | [Terrain collision](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/collision-section/collider-shapes/terrain-colliders). Heightfield terrain has its own accurate collision shape. | - | Terrain Collider | present | crates/engine-physics/src/dim3.rs:148; crates/engine-project-world/src/world/terrain/service/colliders.rs:28 |
| phy-032 | [Physical materials](https://dev.epicgames.com/documentation/en-us/unreal-engine/physical-materials-in-unreal-engine). Assets set friction, restitution and density for surfaces. | Physical Materials | Physics Material / Physics Material 2D | present | crates/engine-project-core/src/simulation/physics/settings.rs:20; crates/engine-project-core/src/simulation/physics/types.rs:73 |
| phy-033 | [Friction and bounce combine modes](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/collision-section/collider-surfaces/class-physics-material). Rules decide how two surfaces' values merge, such as average, min or multiply. | Friction/Restitution Combine Mode | Friction/Bounce Combine | present | crates/engine-project-core/src/simulation/physics/types.rs:49 (CombineRule) |
| phy-034 | [Custom surface types](https://dev.epicgames.com/documentation/en-us/unreal-engine/physics-settings-in-the-unreal-engine-project-settings). Surfaces are tagged so gameplay can pick footstep, impact or decal effects. | Physical Surface types | - | partial | A game can read the hit or contact entity's PhysicsBody material preset name and pick footstep, impact or decal effects from it. Still lacking: the hit or event payload carries no material, there is no surface type separate from the friction/density preset, no per-triangle or per-part surface, and no built-in effect lookup. |

## filtering

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| phy-035 | [Layer or channel collision matrix](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/collision-section/collision-detection). Object categories define which pairs collide, project-wide. | Object channels and responses | Layer Collision Matrix | present | crates/engine-physics/src/layers.rs:17,81; crates/engine-project-core/src/simulation/physics/settings.rs:74 |
| phy-036 | [Block, overlap or ignore responses](https://dev.epicgames.com/documentation/en-us/unreal-engine/collision-in-unreal-engine-overview). Each object declares per category whether it blocks, overlaps or ignores. | Collision Responses | - | partial | Block/ignore per layer pair plus a whole-collider sensor flag; no per-category overlap response. |
| phy-037 | [Named collision presets](https://dev.epicgames.com/documentation/en-us/unreal-engine/collision-response-reference-in-unreal-engine). Reusable profiles bundle object type and responses for quick assignment. | Collision Presets | - | partial | Named layers and materials, but no profile bundling object type, responses and sensor state. |
| phy-038 | [Per-collider layer overrides and pair ignores](https://docs.unity.com/en-us/engine/6000.0/script-reference/unityengine/physics). Individual colliders or pairs can include or exclude collisions beyond the global matrix. | - | Include/Exclude Layers, IgnoreCollision | partial | Arbitrary pair ignore only through low-level exclusion groups; not authorable or on the ECS API. |

## events

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| phy-039 | [Collision hit events](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/collision-section/collider-interactions). Scripts receive callbacks with contact data when solid bodies collide. | Event Hit / OnComponentHit | OnCollision messages | partial | Start/stop events carry no contact point, normal, impulse or relative speed. |
| phy-040 | [Trigger volumes and overlap events](https://dev.epicgames.com/documentation/en-us/unreal-engine/collision-in-unreal-engine-overview). Non-blocking volumes report objects entering and leaving. | Overlap events | Trigger colliders, OnTrigger | present | crates/engine-project-core/src/simulation/physics/types.rs:73 (sensor); crates/engine-project-sim/src/simulation/physics/contacts.rs:1 |
| phy-041 | [Contact modification callbacks](https://docs.unity.com/en-us/engine/6000.0/script-reference/unityengine/physics/contactmodifyevent). Code edits or discards contact points, normals and impulses before solving. | - | Physics.ContactModifyEvent | missing | No user callback to edit or discard contacts. |

## collision detection

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| phy-042 | [Sweep-based continuous collision detection](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/collision-section/collision-detection/continuous). Fast bodies are swept between steps so they do not tunnel through geometry. | Use CCD | Continuous / Continuous Dynamic | present | crates/engine-project-core/src/simulation/physics/types.rs:302 (ccd); crates/engine-physics/src/world.rs:248 |
| phy-043 | [Speculative continuous collision](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/collision-section/collision-detection/continuous). Predicted contacts catch fast linear and rotating bodies more cheaply than sweeps. | - | Continuous Speculative | missing | No speculative (soft) CCD option. |

## queries

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| phy-044 | [Raycasts and line traces](https://dev.epicgames.com/documentation/en-us/unreal-engine/traces-with-raycasts-in-unreal-engine). A ray returns the first object hit between two points. | Line Trace | Physics.Raycast / Linecast | present | crates/engine-project-sim/src/simulation/physics/queries.rs:300; crates/engine-physics/src/features/queries.rs:267 |
| phy-045 | [Shape casts and sweeps](https://docs.unity.com/en-us/engine/6000.0/script-reference/unityengine/physics). A box, sphere or capsule swept along a path reports what it hits. | Box/Sphere/Capsule Trace | BoxCast, SphereCast, CapsuleCast | present | crates/engine-project-sim/src/simulation/physics/queries.rs:419; crates/engine-physics/src/features/queries.rs:334 |
| phy-046 | [Overlap queries](https://docs.unity.com/en-us/engine/6000.0/script-reference/unityengine/physics). A volume test lists all colliders currently intersecting it. | Overlap queries | OverlapBox/Sphere/Capsule | present | crates/engine-project-sim/src/simulation/physics/queries.rs:528; crates/engine-physics/src/features/queries.rs:417 |
| phy-047 | [Multi-hit queries](https://dev.epicgames.com/documentation/en-us/unreal-engine/traces-with-raycasts-in-unreal-engine). One query returns every hit along the ray or sweep, not only the first. | Multi trace | RaycastAll | present | crates/engine-project-sim/src/simulation/physics/queries.rs:338,444 |
| phy-048 | [Query filtering by channel or layer](https://dev.epicgames.com/documentation/en-us/unreal-engine/traces-with-raycasts-in-unreal-engine). Queries see only chosen channels, object types, layers or triggers. | Trace Channel / Object Type | LayerMask, QueryParameters | present | crates/engine-physics/src/features/queries.rs:73 (QueryFilter) |
| phy-049 | [Asynchronous and batched queries](https://docs.unity.com/en-us/engine/6000.0/script-reference/unityengine/raycastcommand). Many queries run off the main thread and return results later. | AsyncLineTrace / AsyncSweep | RaycastCommand | missing | No batched or off-thread queries. |
| phy-050 | [Closest point and distance queries](https://docs.unity3d.com/Packages/com.unity.physics@1.3/manual/collision-queries.html). Code finds nearest points between a point or collider and nearby shapes. | - | Physics.ClosestPoint; distance queries | partial | Point-to-collider only; no collider-to-collider closest points or distance. |
| phy-051 | [Penetration depth computation](https://docs.unity.com/en-us/engine/6000.0/script-reference/unityengine/physics/computepenetration). Returns the direction and distance needed to separate two overlapping colliders. | - | Physics.ComputePenetration | missing | No query returning separation direction and distance. |
| phy-052 | [Surface UV from hit results](https://dev.epicgames.com/documentation/en-us/unreal-engine/physics-settings-in-the-unreal-engine-project-settings). A trace reports the texture coordinate at the hit point for painting or effects. | Support UV From Hit Results | - | missing | Hits report no UV or triangle index. |

## joints

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| phy-053 | [Fixed, hinge and ball joints](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/joints-section/joints). Joints weld bodies or restrict them to hinge or ball-and-socket motion. | Physics Constraint Component | Fixed, Hinge, Character Joint | present | crates/engine-physics/src/features/joints/dim3.rs:108,115,139; crates/engine-project-sim/src/simulation/physics/joints/api.rs:29 |
| phy-054 | [Configurable six-degree-of-freedom joint](https://dev.epicgames.com/documentation/en-us/unreal-engine/physics-constraint-reference-in-unreal-engine). Each linear and angular axis can be free, limited or locked. | Linear and Angular Limits | Configurable Joint | present | crates/engine-physics/src/features/joints/dim3.rs:186; crates/engine-physics/src/features/joints/common.rs:6 |
| phy-055 | [Spring and soft limits](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/joints-section/create-configurable-joint/class-configurable-joint). Joints and limits yield elastically with stiffness, damping and restitution. | Soft Constraint | Spring Joint, Limit Spring | partial | Spring joint and motors exist; joint limits are hard, with no stiffness, damping or restitution. |
| phy-056 | [Joint motors and drives](https://dev.epicgames.com/documentation/en-us/unreal-engine/physics-constraint-reference-in-unreal-engine). Joints drive toward target positions, rotations or velocities with force limits. | Linear/Angular Motor | Joint Drive | present | crates/engine-physics/src/features/joints/common.rs:43,72,81; crates/engine-project-sim/src/simulation/physics/joints/api.rs:68 |
| phy-057 | [Breakable joints](https://dev.epicgames.com/documentation/en-us/unreal-engine/physics-constraint-reference-in-unreal-engine). A joint breaks when force or torque passes a threshold. | Linear/Angular Breakable | Break Force / Break Torque | present | crates/engine-physics/src/features/joints/common.rs:111; crates/engine-project-sim/src/simulation/physics/joints/api.rs:191 |
| phy-058 | [Joint plasticity](https://dev.epicgames.com/documentation/en-us/unreal-engine/physics-constraint-reference-in-unreal-engine). Joints permanently deform their rest pose once strained past a threshold. | Linear/Angular Plasticity | - | missing | No joint plasticity. |
| phy-059 | [Joint projection and stabilisation](https://dev.epicgames.com/documentation/en-us/unreal-engine/physics-constraint-reference-in-unreal-engine). Corrective projection, dominance or mass scaling stops stretched or jittering chains. | Projection, Shock Propagation, Parent Dominates | Projection Mode, Mass Scale | partial | No joint projection, dominance or mass scaling. |
| phy-060 | [Reduced-coordinate articulations](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/articulations-section/physics-articulations). Jointed trees solve without joint drift, suiting robot arms and long chains. | - | Articulation Body | missing | No reduced-coordinate articulations. |

## ropes

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| phy-061 | [Cable and rope component](https://dev.epicgames.com/documentation/en-us/unreal-engine/cable-components-in-unreal-engine). A particle chain renders swaying ropes attached to actors or sockets. | Cable Component | - | missing | No particle-chain rope component with rendering or socket attachment. |

## ragdolls

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| phy-062 | [Ragdoll setup tooling](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/ragdoll). Tools generate bodies and joints for a skeletal character automatically. | Physics Asset creation | Ragdoll Wizard | present | crates/engine-project-sim/src/simulation/physics/ragdoll/api.rs:345 (ragdoll_from_hierarchy) |
| phy-063 | [Ragdoll body and constraint editor](https://dev.epicgames.com/documentation/en-us/unreal-engine/physics-asset-editor-in-unreal-engine). A dedicated editor shapes, constrains and test-simulates a character's physics bodies. | Physics Asset Editor | - | missing | No visual body/constraint editor or in-editor test simulation. |
| phy-064 | [Physical animation blending](https://dev.epicgames.com/documentation/en-us/unreal-engine/physics-components-in-unreal-engine). Selected bones simulate on top of playing animation for reactive hits. | Physical Animation Component | - | present | crates/engine-project-core/src/simulation/physics/ragdoll/component.rs:99,136; crates/engine-project-sim/src/simulation/physics/ragdoll/api.rs:153,229 (a partial bone list with pinned root runs on an animated skeleton) |
| phy-065 | [Spring-damper body control](https://dev.epicgames.com/documentation/en-us/unreal-engine/API/Plugins/PhysicsControl). Controls drive simulated bodies toward animated targets with tunable profiles. | Physics Control plugin | - | partial | Joint-space motors with global gains and per-bone multiplier only; no world-space controls or named profiles. |
| phy-066 | [Lightweight secondary-motion simulation in animation](https://dev.epicgames.com/documentation/en-us/unreal-engine/animation-blueprint-rigid-body-in-unreal-engine). Ponytails, chains and dangling bones simulate inside the animation graph. | RigidBody anim node | - | missing | No lightweight secondary-motion node in animation. |

## character

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| phy-067 | [Kinematic character controller](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/character-control-section/class-character-controller). A script-driven capsule moves with collision, sliding along walls without rigid body forces. | Character Movement Component | Character Controller | present | crates/engine-physics/src/features/character.rs:308; crates/engine-project-core/src/simulation/physics/character/component.rs |
| phy-068 | [Slope limit and stair stepping](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/character-control-section/class-character-controller). Characters climb small steps and refuse slopes steeper than a limit. | Walkable Slope | Slope Limit, Step Offset | present | crates/engine-physics/src/features/character.rs:83,87; crates/engine-physics/src/features/character/step.rs (try_autostep) |
| phy-069 | [Ground detection and snapping](https://docs.unity3d.com/Packages/com.unity.charactercontroller@1.3/manual/concepts-grounding.html). Characters stay attached over downward slope changes and report grounded state. | Character Movement Component | ECS grounding, SnapToGround | present | crates/engine-physics/src/features/character.rs:89,164; crates/engine-project-sim/src/simulation/physics/character.rs:475 |
| phy-070 | [Walk, fall, jump and crouch modes](https://dev.epicgames.com/documentation/en-us/unreal-engine/setting-up-character-movement). Built-in movement handles walking, jumping, falling and crouching with tunable friction and speed. | Character Movement Component | Character Controller package | partial | Walk, fall and jump only: no crouch, acceleration, braking friction or air control. |
| phy-071 | [Swimming and flying modes](https://dev.epicgames.com/documentation/en-us/unreal-engine/movement-components-in-unreal-engine). Built-in modes handle swimming with buoyancy and free flight. | Character Movement Component | - | partial | Flight only by zero gravity; no swimming mode or water interaction for characters. |
| phy-072 | [Moving platform support](https://docs.unity3d.com/Packages/com.unity.charactercontroller@1.3/manual/concepts-parenting.html). Characters inherit the motion of platforms they stand on. | Replicated based movement | Character parenting | present | crates/engine-physics/src/features/character/step.rs:13 (platform_displacement) |
| phy-073 | [Root motion movement](https://dev.epicgames.com/documentation/en-us/unreal-engine/understanding-networked-movement-in-the-character-movement-component-for-unreal-engine). Animation-authored motion drives the character's collision capsule. | Root Motion | - | missing | No root motion driving the capsule. |
| phy-074 | [Predicted networked character movement](https://dev.epicgames.com/documentation/en-us/unreal-engine/understanding-networked-movement-in-the-character-movement-component-for-unreal-engine). Clients predict movement and the server validates and corrects it. | Character Movement Component replication | - | partial | Prediction library is not wired to the character controller; the game implements the simulation step. |
| phy-075 | [Custom movement modes](https://dev.epicgames.com/documentation/en-us/unreal-engine/understanding-networked-movement-in-the-character-movement-component-for-unreal-engine). Developers add their own movement states with custom per-mode physics. | MOVE_Custom | Character processor callbacks | partial | Code can drive velocity and settings, but there is no custom movement-mode registry or per-mode physics hook. |
| phy-076 | [Modular rollback movement framework](https://dev.epicgames.com/documentation/en-us/unreal-engine/mover-in-unreal-engine). Composable movement for any actor with rollback networking. | Mover plugin | - | partial | No composable movement framework for arbitrary actors on top of rollback. |
| phy-077 | [Projectile movement](https://dev.epicgames.com/documentation/en-us/unreal-engine/movement-components-in-unreal-engine). A component moves projectiles with gravity, bouncing and homing. | Projectile Movement Component | - | missing | No projectile movement component with bounce or homing. |

## vehicles

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| phy-078 | [Raycast wheel and suspension model](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/collision-section/collider-shapes/wheel-colliders/class-wheel-collider). Wheels with spring suspension and slip-curve tyre friction support ground vehicles. | Chaos Vehicles wheels | Wheel Collider | present | crates/engine-physics/src/features/vehicle/desc.rs:18,175; crates/engine-physics/src/features/vehicle/tyre.rs:148 |
| phy-079 | [Engine and drivetrain simulation](https://dev.epicgames.com/documentation/en-us/unreal-engine/how-to-set-up-vehicles-in-unreal-engine). Torque curves, transmission, gears and clutch drive the wheels. | Chaos Vehicles | Unity Vehicles package | partial | Torque curve, gears and differential exist; no clutch slip or engine inertia. |
| phy-080 | [Aerofoils and thrusters](https://dev.epicgames.com/documentation/en-us/unreal-engine/chaos-modular-vehicles-overview). Vehicles gain lift, downforce and thrust from attachable modules. | Chaos Vehicles aerofoils/thrusters | - | partial | Chassis drag and downforce only; no aerofoil lift surfaces or thrusters. |
| phy-081 | [Modular breakable vehicles](https://dev.epicgames.com/documentation/en-us/unreal-engine/chaos-modular-vehicles-overview). Vehicles are assembled from simulation modules that can be added or broken off at runtime. | Chaos Modular Vehicles | - | missing | No assembly from modules that can break off. |

## cloth

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| phy-082 | [Skinned character cloth](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/class-cloth). Garments on skeletal meshes simulate with stiffness, damping and wind-like forces. | Chaos Cloth | Cloth component | partial | Grid or inline-mesh cloth with pins and wind; no skinned garment with per-vertex max distance, and model meshes cannot be imported as cloth. |
| phy-083 | [In-editor cloth weight painting](https://dev.epicgames.com/documentation/en-us/unreal-engine/clothing-tool-in-unreal-engine). Artists paint how far each vertex may move from the skinned pose. | Clothing Tool | Edit Constraints tool | missing | No in-editor cloth painting. |
| phy-084 | [Cloth collision against character proxies](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/class-cloth). Cloth collides with capsules, spheres or physics asset bodies of the wearer. | Cloth Physics Asset | Cloth capsule/sphere colliders | partial | Ragdoll bone bodies are not cloth proxies, so the wearer needs hand-authored kinematic bodies; only vertices collide. |
| phy-085 | [Cloth self-collision and inter-collision](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/class-cloth). Cloth particles avoid passing through themselves or other cloth. | - | Self Collision, InterCollision | missing | No cloth self or inter-cloth collision. |
| phy-086 | [Node-based cloth asset authoring](https://dev.epicgames.com/documentation/en-us/unreal-engine/panel-cloth-editor-overview). A graph builds reusable cloth assets from panel meshes with weight transfer. | Panel Cloth Editor (Dataflow) | - | missing | No node-based cloth asset authoring. |
| phy-087 | [Machine-learned cloth deformation](https://dev.epicgames.com/documentation/en-us/unreal-engine/machine-learning-cloth-simulation-overview). A trained model predicts wrinkled cloth from the skeletal pose instead of simulating. | ML Deformer cloth | - | missing | No ML cloth deformation. |

## soft body

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| phy-088 | [Tetrahedral soft body and muscle simulation](https://dev.epicgames.com/documentation/en-us/unreal-engine/chaos-flesh-overview). Volumetric meshes deform by material properties for muscles and flesh. | Chaos Flesh | - | partial | No tetrahedralisation of models, skinned render-mesh binding or muscle activation. |
| phy-089 | [Cached deformation playback](https://dev.epicgames.com/documentation/en-us/unreal-engine/chaos-flesh-overview). Offline high-resolution simulation is cached and replayed or scrubbed at runtime. | Chaos Flesh caching | - | missing | No cached deformation playback. |

## hair

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| phy-090 | [Strand groom simulation](https://dev.epicgames.com/documentation/en-us/unreal-engine/hair-physics-in-unreal-engine-overview). Guide strands simulate on the GPU with stretch and bend constraints. | Groom physics (Niagara) | - | missing | No strand simulation. |
| phy-091 | [Hair body and self collision](https://dev.epicgames.com/documentation/en-us/unreal-engine/enabling-physics-simulation-on-grooms-in-unreal-engine). Strands collide with character physics bodies and each other via a grid. | Groom collision constraints | - | missing | No hair collision. |
| phy-092 | [Per-LOD hair simulation control](https://dev.epicgames.com/documentation/en-us/unreal-engine/enabling-physics-simulation-on-grooms-in-unreal-engine). Hair simulation is enabled or disabled per level of detail to save cost. | Groom LOD simulation override | - | missing | No hair LOD control. |

## destruction

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| phy-093 | [Pre-fracturing tools](https://dev.epicgames.com/documentation/en-us/unreal-engine/destruction-overview). Meshes are fractured in the editor into pieces that can break apart. | Fracture Mode, Geometry Collections | - | partial | Fracture is computed at load or on demand; no editor tool to fracture, inspect and save pieces. |
| phy-094 | [Hierarchical clustering and damage thresholds](https://dev.epicgames.com/documentation/en-us/unreal-engine/destruction-overview). Pieces stay grouped as one body until strain exceeds per-level thresholds. | Clustering, Damage Threshold | - | missing | No piece clustering with per-level thresholds. |
| phy-095 | [Structural connection graph and anchoring](https://dev.epicgames.com/documentation/en-us/unreal-engine/destruction-overview). Neighbouring pieces are linked, and anchored pieces hold structures up until links break. | Connection graph, Anchor Field | - | missing | No connection graph or anchoring; a body shatters all at once. |
| phy-096 | [Destruction cache and replay](https://dev.epicgames.com/documentation/en-us/unreal-engine/destruction-overview). Complex destruction is recorded and replayed cheaply at runtime. | Chaos Cache System | - | missing | No recorded destruction playback. |
| phy-097 | [Break and collision event data for effects](https://dev.epicgames.com/documentation/en-us/unreal-engine/physics-settings-in-the-unreal-engine-project-settings). Break, collision and debris data drive particles and sounds. | Chaos break/collision/trailing data | - | partial | Fracture and contact events exist, but no collision points, impulses or debris velocities in event data. |

## 2D physics

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| phy-098 | [2D rigid bodies and body types](https://docs.unity.com/en-us/engine/6000.0/manual/unity2d/2d-physics/rigidbody-2d/body-types). A separate 2D engine simulates dynamic, kinematic and static bodies. | Box2D 2D physics setting | Rigidbody 2D | present | crates/engine-project-core/src/simulation/physics/types.rs:207; crates/engine-physics/src/dim2.rs:45; crates/engine-project-sim/src/simulation/physics/bodies.rs:371 |
| phy-099 | [2D collider shapes](https://docs.unity.com/en-us/engine/6000.0/manual/unity2d/2d-physics/collider-2d). Circle, box, capsule, polygon, edge and custom shapes collide in 2D. | - | Collider 2D components | partial | No open edge/polyline shape; polygons must be convex or triangulated. |
| phy-100 | [2D composite and tilemap collision](https://docs.unity.com/en-us/engine/6000.0/manual/unity2d/2d-physics/collider-2d/composite-collider-2d). Tile and child colliders merge into one efficient collision outline. | - | Composite Collider 2D, Tilemap Collider 2D | partial | Merged tile boxes feed only the gameplay2d kinematic solver, so 2D rigid bodies do not collide with tilemaps; polygon tiles become bounding boxes; no child-collider composite. |
| phy-101 | [2D joints](https://docs.unity.com/en-us/engine/6000.0/manual/unity2d/2d-physics/2d-joints). Distance, hinge, slider, spring, friction, relative, wheel and target joints connect 2D bodies. | - | Joint 2D components | partial | No wheel, target, relative or friction joint presets. |
| phy-102 | [One-way platforms and conveyor effectors](https://docs.unity.com/en-us/engine/6000.0/manual/unity2d/2d-physics/effectors-2d). Ready-made effectors give one-way platforms, conveyors and area forces. | - | Platform, Surface, Area Effector 2D | missing | No one-way platforms, conveyor or area effectors. |
| phy-103 | [Low-level data-oriented 2D physics](https://docs.unity.com/en-us/engine/6000.3/manual/unity2d/2d-physics-api/get-started/introduction). A multithreaded Box2D v3 script API creates large numbers of bodies without components. | - | LowLevelPhysics2D (Physics Core 2D) | partial | Component-free 2D API exists but is single threaded with no batch creation. |

## buoyancy and fluids

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| phy-104 | [3D buoyancy on water surfaces](https://dev.epicgames.com/documentation/en-us/unreal-engine/water-buoyancy-component-in-unreal-engine). Objects float by sampling water height at chosen points. | Water Buoyancy Component | HDRP Water surface queries | present | crates/engine-water/src/buoyancy.rs:94; crates/engine-project-world/src/world/water/service/buoyancy.rs:141 |
| phy-105 | [River current and water drag forces](https://dev.epicgames.com/documentation/en-us/unreal-engine/water-buoyancy-component-in-unreal-engine). Water applies flow, shore push and drag to floating bodies. | Buoyancy river and drag forces | Buoyancy Effector 2D | partial | River flow and drag exist; no shore push. |
| phy-106 | [Real-time fluid simulation](https://dev.epicgames.com/documentation/en-us/unreal-engine/fluid-simulation-in-unreal-engine). Grid or particle solvers simulate smoke, fire, liquids and waves. | Niagara Fluids | - | partial | CPU 3D particle liquid only: no grid smoke or fire, no 2D, no GPU. |

## determinism

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| phy-107 | [Deterministic simulation](https://docs.unity3d.com/Packages/com.unity.physics@1.3/manual/index.html). The same inputs give the same results, for replays and lockstep style networking. | - | Unity Physics; LowLevelPhysics2D | present | crates/engine-project-sim/src/simulation/physics/stepping.rs:79; crates/engine-physics/Cargo.toml:17; crates/engine/Cargo.toml:23; crates/engine-xpbd/tests/determinism.rs |
| phy-108 | [Enhanced determinism setting](https://docs.unity.com/en-us/engine/6000.0/manual/unity-editor/editor-settings-reference/comp-manager-group/class-physics-manager). A setting keeps an island's results stable when unrelated objects are added. | - | Enable Enhanced Determinism | partial | No setting or guarantee that unrelated objects leave an island's result unchanged. |

## networked physics

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| phy-109 | [Server-state physics replication](https://dev.epicgames.com/documentation/en-us/unreal-engine/networked-physics-overview). Simulated bodies on clients blend or snap toward authoritative server state. | Default / Predictive Interpolation replication | Netcode interpolated ghosts | partial | Replicas carry transform and velocity only; simulated client bodies cannot blend or snap toward server state. |
| phy-110 | [Predicted physics with rewind and resimulation](https://docs.unity3d.com/Packages/com.unity.netcode@1.9/manual/physics.html). Clients predict physics, then rewind and resimulate when server state diverges. | Resimulation mode | Netcode for Entities predicted physics | missing | No physics state snapshot, rewind and resimulation. |
| phy-111 | [Lag-compensated hit queries](https://docs.unity3d.com/Packages/com.unity.netcode@1.9/manual/server-rewind.html). The server queries past collision worlds to validate a delayed client's shots. | - | PhysicsWorldHistorySingleton | present | crates/engine-project-net/src/networking/lagcomp.rs:224,266; crates/engine-net-predict/src/lagcomp.rs:574 |

## debugging

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| phy-112 | [In-viewport physics visualisation](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/physics-debug-visualization). Colliders, contacts, sleep states and queries are drawn and filtered in the scene. | Chaos debug visualisation | Physics Debug window | partial | Hulls and meshes show only bounds, queries are not drawn, filtering is a few toggles, and there is no editor viewport integration. |
| phy-113 | [Physics record and frame-by-frame replay](https://dev.epicgames.com/documentation/en-us/unreal-engine/chaos-visual-debugger-in-unreal-engine). Simulation state is recorded and inspected step by step, locally or remotely. | Chaos Visual Debugger | Havok Visual Debugger | missing | No physics recording or frame-by-frame inspector. |
| phy-114 | [Physics profiler counters](https://docs.unity.com/en-us/engine/6000.0/manual/physics-section/physics-overview/profiler-physics). Profiler modules chart body, contact, query and memory counts. | - | Physics and Physics 2D Profiler modules | partial | Counts and step status only; no charted query counts, physics timings or memory. |

## Added in review

| ID | Feature | Unreal | Unity | Farwake | Evidence or gap |
| --- | --- | --- | --- | --- | --- |
| phy-115 | [Wind sources](https://docs.unity3d.com/ScriptReference/WindZone.html). Placeable directional or local wind that drives cloth, hair, foliage and particles. | Wind Directional Source | Wind Zone | partial | Placeable directional or local wind source shared by cloth, foliage and particles; particles get no wind |
| phy-116 | [Physics and water volumes](https://dev.epicgames.com/documentation/en-us/unreal-engine/API/Runtime/Engine/GameFramework/APhysicsVolume). Volumes that change terminal velocity, fluid friction or water state for bodies and characters inside them. | Physics Volume | - | partial | Generic physics volumes that override terminal velocity or fluid friction; water state and swimming for character controllers |
| phy-117 | [Body velocity and depenetration limits](https://docs.unity3d.com/ScriptReference/Rigidbody-maxDepenetrationVelocity.html). Per-body or project caps on linear speed, angular speed and depenetration velocity that keep the simulation stable. | Max Angular Velocity, Max Depenetration Velocity | Rigidbody.maxLinearVelocity, maxAngularVelocity, maxDepenetrationVelocity | missing | No per-body or project caps on linear, angular or depenetration velocity. |
| phy-118 | [Scripted force and torque API with force modes](https://docs.unity3d.com/ScriptReference/Rigidbody.AddForce.html). Code applies continuous force, acceleration, impulse or velocity change, optionally at a world point. The catalogue only covers the constant-force component. | Add Force, Add Force at Location, Add Torque | Rigidbody.AddForce, AddForceAtPosition, AddTorque, ForceMode | partial | No continuous force, torque or acceleration API, no impulse at a world point, no force modes, and nothing callable from scripts or graphs. |
| phy-119 | [Viewport collider shape editing](https://docs.unity3d.com/Manual/class-BoxCollider.html). Editor handles to size, move and author collision shapes on an object. | Static Mesh Editor collision primitives | Edit Collider handles | missing | Viewport handles to size, move and author collision shapes |
| phy-120 | [Fixed physics-step callbacks](https://docs.unity3d.com/ScriptReference/MonoBehaviour.FixedUpdate.html). Game code runs once per physics step to apply forces and read state in sync with the simulation. | Async Physics Tick Component / substep callbacks | MonoBehaviour.FixedUpdate | partial | A public or script callback on each physics substep; game code only runs once per runtime tick |
| phy-121 | [Joint reaction force readback](https://docs.unity3d.com/ScriptReference/Joint-currentForce.html). Code reads the force and torque a constraint is currently applying. | Get Constraint Force | Joint.currentForce / currentTorque | present | crates/engine-physics/src/features/joints/shared.rs:201-214 (JointState force and torque); crates/engine-project-sim/src/simulation/physics/joints/api.rs:133 joint_state returns JointReadout. |
| phy-122 | [Destruction debris removal and lifetime](https://dev.epicgames.com/documentation/en-us/unreal-engine/chaos-destruction-overview). Broken pieces are put to sleep, shrunk or removed after a time to bound cost. | Geometry Collection removal on sleep / on break | - | present | crates/engine-project-core/src/simulation/physics/destruction/component.rs:59-81,214-215 (lifetime, sleep_velocity); crates/engine-project/tests/physics/physics_destruction.rs:454,510 (expiry and capped recycling pool) |

## Only in Farwake

Capabilities found in the source that the lists above do not name.

| Feature | Evidence |
| --- | --- |
| Headless physics query and debug tools over MCP. Tools load a scene, step physics headless, run queries or dump the debug view without running game code. | crates/engine-mcp/src/tools/physics.rs:24,122; crates/engine-project-sim/src/simulation/physics/request.rs:1 |
| Capacity budgets and pressure reporting. Body, event and coupling-proxy budgets with starved-body retry, drop counters and warning events. | crates/engine-project-sim/src/simulation/physics/pressure.rs:58,203 |
| Debris pooling and lifetime management. Fragment lifetime, forced sleep, named debris pools with caps and recycle policies. | crates/engine-project-core/src/simulation/physics/destruction/component.rs:38,59,62 |
| Accumulated-damage and impact-weighted fracture. Fracture by impulse threshold or accumulated health, with fragment seeds clustered at the hit point. | crates/engine-project-core/src/simulation/physics/destruction/component.rs:112-121; crates/engine-destruction/src/lib.rs:35 |
| 2D polygon fracture library. Fractures 2D polygons; library only, not wired to the runtime. | crates/engine-destruction/src/fracture2d.rs |
| Two-way particle and rigid-body coupling. Fluid, cloth and soft-body solvers apply reaction impulses back to dynamic bodies with a scale and layer mask. | crates/engine-project-sim/src/simulation/physics/deformables/colliders.rs:119; crates/engine-xpbd/src/proxy.rs:14 |
| Built-in physics render features. Draws cloth, soft bodies, fluid impostors, fracture fragments and debug lines in the desktop runtime. | crates/engine-physics-render/src/extract.rs:200; crates/engine-desktop/src/defaults.rs:13 |
