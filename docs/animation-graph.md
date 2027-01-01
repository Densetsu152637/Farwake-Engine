# Animation pose graphs

Animation assets of kind `graph` use the shared `engine-graph` version 1 document
with `kind: "animation"`. `engine_animation::graph::kind()` exposes the same
node palette, ports and parameter declarations to project validation, the editor
and MCP `graph_schema`, `graph_validate` and `graph_edit` tools.

`Graph::compile` validates structure and semantics before building a bounded
pose dependency DAG. Every node must contribute to exactly one `output`. Edges
carry the custom type `animation.pose` from a source's `pose` output into a
consumer input. Semantic errors use `animation.graph.invalid`; structural errors
retain the shared validator codes. Source outputs can feed several consumers. Samples/states are
ordered by their incoming edges in the document's `edges` array.

| Node | Inputs | Parameters |
| --- | --- | --- |
| `output` | `pose` | None |
| `retarget_clip` | None | source `clip`, explicit `source_rig`, `target_rig`, `mapping`; optional speed/looping; [contract](animation-retargeting.md) |
| `clip` | None | `clip` animation asset ID; `looping` (default true), `speed` (0–100, default 1) |
| `blend` | `a`, `b` | `parameter`: float variable name; clamped to 0–1 |
| `blend1d` | ordered `samples` | `parameter`, strictly increasing `positions` |
| `blend2d` | ordered `samples` | float variable names `x`, `y`; `positions: [[x,y],...]`, `triangles: [[i,j,k],...]` |
| `state_machine` | ordered `states` | unique state names `states`, `initial`, ordered `transitions`; `state_events` (default false) |
| `custom_pose` | ordered `inputs`, may be empty | registered `node` name; `config` JSON for it |
| `ik_two_bone` | `input` | joint indices `root`, `mid`, `end`; Vec3 variables `target`, `pole`; float `weight`; `min_bend`, `max_bend` |

Variables are `float`, `bool` or `vec3`; omitted defaults are zero, false or
`[0,0,0]`. Float and vector component values
must fit finite f32. A transition is an object such as
`{"from":"idle","to":"walk","parameter":"speed","op":"gt","value":0.1,"duration":0.2}`.
Transition conditions use bool or float variables; Vec3 variables are IK controls.
Operators are `eq`, `ne`, `gt`, `ge`, `lt`, `le`; bool conditions support only
`eq` and `ne`. A transition must reference declared states and a variable of the
same type as its value. Self transitions are rejected. Duration is 0–60 seconds.

### Transition conditions and options

Instead of the flat `parameter`/`op`/`value` triple a transition may give a
`condition` object. Terms are a comparison (`{"parameter","op","value"}`),
`{"all":[...]}`, `{"any":[...]}`, `{"not":term}`, `{"trigger":"name"}` and
`{"clip_finished":true}`. One condition has at most 4 levels and 32 terms
(diagnostic `animation.graph.limit`); the shared validator also limits the depth
and size of the whole `transitions` value (`graph.limit.value`).

| Field | Meaning |
| --- | --- |
| `from: "*"` | Any state. It never re-enters the active state |
| `exit_time` | Seconds (0–60) the machine must have spent in the source state. It may be the only condition |
| `curve` | `linear` (default), `ease_in`, `ease_out`, `ease_in_out` |
| `mode` | `crossfade` (default) or `inertialize` |
| `restart` | Rewinds the clips and nested machines feeding the target state (default false) |

A trigger names a bool variable that defaults to false. The transition that reads
a set trigger outside `not` resets it and its component override when taken.
`all` and `any` stop at the first decisive term. Triggers in skipped terms
stay set for a later transition. `clip_finished` holds
when every clip that contributed to the source state in the previous update had
reached its end; a looping clip never finishes.

`inertialize` switches to the target state at once, records the difference between
the displayed pose and the target pose, and decays that offset to zero over the
duration along `curve`. The state left behind is not evaluated while the offset
decays (its clip clocks still advance), unless another node also reads it.

A machine with `state_events` reports `enter`, `update` (once per update) and
`exit` for its active state through `GraphPlayer::state_events`. A project graph
player targets its owner for next-tick delivery as `animation.state.enter`,
`animation.state.update` and `animation.state.exit` with the payload
`{"graph","machine","state"}`.

The simulation queues clip events and state changes in player order. After
navigation, physics and skinning, it queues `animation.state.update` events in
player and machine order until the queue is full. It skips any remaining updates
for that tick. Use `simulation::dropped_animation_state_updates(world)` to read
the total skipped since the last simulation install or reset. Clip, enter and
exit events still report `event.capacity` if they cannot fit.

## Custom pose nodes

A game or plugin implements `engine_animation::graph::PoseNode` and calls
`register_pose_node(name, build)` before it loads a project that uses the node.
`build` receives the authored `config`. The node returns one local pose per rest
joint from `PoseContext` (inputs, rest pose, skeleton, parameters, time step) and
keeps no per-player state. Registration is process-wide, holds at most 256 names,
and graphs naming an unregistered node fail validation.

## Evaluation

`GraphPlayer::new(Arc<Graph>, rest_pose, resolved_clips)` binds clips with matching
joint counts and validates the rest pose. `set_parameters` atomically replaces
variable overrides; omitted variables return to defaults. `update(dt)` accepts
0–60 seconds and returns events; `pose()` exposes evaluated local transforms.
`GraphPlayer::with_parameters(graph, rest, clips, &overrides)` applies initial
overrides before the first evaluation.
`GraphPlayer::with_skeleton(graph, skeleton, clips, &overrides)` binds the complete
Skeleton hierarchy and effective initial controls for IK nodes;
`new` rejects IK graphs instead of guessing a hierarchy. Invalid time, pose, IK
geometry or event overflow leaves the previous clocks and pose intact.
Parameter-only changes preserve playback clocks and machine state.

All clip nodes run continuous independent clocks, including inactive states;
state entry restarts a clip only when its transition sets `restart`. Every node is evaluated once in dependency
order. `blend1d` interpolates neighboring positions and clamps at the endpoints.
`blend2d` uses barycentric coordinates in the first containing authored triangle;
outside the authored triangles it projects to the nearest triangle edge. Equal
distance ties follow authored triangle/edge order. Duplicate points/triangles,
unused points, invalid indices and degenerate triangles are rejected. Authors
supply triangle topology explicitly; gaps and overlaps follow these same
selection rules. Multiple poses blend in authored input order using normalized
incremental translation/scale lerp and quaternion slerp.

Each machine takes at most one transition per update, first matching its current
state in authored transition order. Fades freeze the displayed source pose and
advance the target pose, matching the existing Animator crossfade convention.
An interrupted fade freezes its current display so interruption is continuous.
Only incoming-state events are emitted during a fade. Other blends emit events
from positive-weight contributing clip nodes; shared nodes emit once. Event order
is clip-node document order, then the clip's chronological event order. Initial
construction emits no events, and zero-time events follow existing loop rules.

Limits are 256 nodes, 1024 edges, 64 variables, 64 samples/states per blend/machine,
128 triangles or transitions, 262144 joint-node pose entries per player, and
4096 emitted events per update. Existing clip/joint/key/event traversal limits
also apply, together with shared graph JSON size, depth and entry limits.
This is CPU pose evaluation and skinning. Explicit [rotation retargeting](animation-retargeting.md)
provides a source-clip leaf with optional local root translation. General root-motion
extraction, morph targets and a timeline sequencer remain separate features.

## Constraint, chain IK and bone nodes

These nodes change one `input` pose. Positions and directions are in skeleton
coordinates; without a `rig` every binding is its own root, so they are the
entity's parent space. Rotations given as vec3 variables are XYZ Euler angles in
radians. A `weight` is a number in 0–1 or the name of a float variable that stays
in 0–1; weight zero keeps the input pose.

| Node | Parameters |
| --- | --- |
| `look_at` | `joint`, `targets`, `axis` (local, default +Z), `limit` (0..PI from the input orientation), `weight` |
| `chain_ik` | `joints` (2–32, parent to child), vec3 `target`, `solver` `fabrik` or `ccd`, `iterations` (1–64), `tolerance`, `weight`; needs a `rig` |
| `twist` | `source` joint, `joints: [{"joint","fraction"}]` (at most 16), `axis` (default +X), `weight` |
| `position_constraint`, `rotation_constraint`, `parent_constraint` | `joint`, `sources` (1–8), `weight` |
| `bone_override` | `joint`, `operation` `set`, `offset` or `copy`; vec3 variables `translation`, `rotation`, `scale`, or `source` joint for `copy`; `weight` |

A source or look-at target is either `{"joint": i}`, a joint of the bound rig, or
vec3 variables: `position`, `rotation`, or both for `parent_constraint`. Each may
give a `weight`, `offset` and `rotation_offset` (in the source's frame). Sources
average by weight; a total below one reduces the node's influence by that factor.
Graphs never name entities, so a despawned target cannot dangle: the host that
drives the variables decides what they hold, and sets the source weight to zero
to drop it. A look-at target that falls on the joint changes nothing. Caps report
`animation.graph.limit`; bad chains and joint indices fail when the player binds
the rig. These nodes require positive uniform scale on the joint and its
ancestors (bone overrides and twist do not).

## Humanoid IK, grounding and foot locking

`humanoid_ik` changes one `input` pose of a rigged graph. `definition` names the
chains by joint index: `pelvis`, `head` and the three-joint `left_hand`,
`right_hand`, `left_foot`, `right_foot` (parent to child). `goals` gives, per
chain name, a vec3 variable `position`, optional `rotation` (XYZ Euler radians)
and `hint` (the point an elbow or knee bends toward) and a `weight`. `gaze` is
`{"target", "weight", "limit", "axis"}` for the head. Positions are in skeleton
coordinates. A script or native system sets them through the component's
`parameters`, for example with `engine.component_set`. Non-finite values are
rejected and leave the pose unchanged; unknown chain names fail validation and
indices outside the rig fail binding.

`grounding` is off unless the node has it:
`{"ray_start": 0.5, "ray_length": 0.5, "max_pelvis": 0.3, "max_slope": 1.047,
"weight": 1, "left_lock": "var", "right_lock": "var"}`. Each foot is traced along
world down from above its animated ankle. The model's origin plane is the ground
the animation was authored for: the ankle moves by the height of the hit above
that plane and turns with the surface normal, and the pelvis lowers to the lowest
foot, never more than `max_pelvis` and never up. A foot with no hit (or a surface
steeper than `max_slope`) keeps its animated pose. While a lock variable is true
the foot holds the world position and rotation it had when the lock began. An
explicit foot goal releases its lock and excludes that foot from grounding and
pelvis adjustment until the goal is released.

A project graph player traces 3D colliders (sensors, its own entity, its bound
joints and their common parent are skipped). Only distinct live 3D bodies count
toward the exclusion limit of 1,024. Exceeding it returns a query error.
The animation stage runs before
physics, so a trace hits the colliders as the physics stage of the previous update
left them. The
common parent of the bound joints places the skeleton in the world. A native host
of `GraphPlayer` passes both through `update_in_world`. `Graph::uses_world_space`
identifies graphs that need the owner transform. Clip-only graphs evaluate in
local space even when they have a rig.

The project moves remembered foot locks and chain points into the new local
frame on a floating-origin shift. A rig without an external parent keeps the
origin of its bound rest pose, including across clip overrides. Ground probes
and spring evaluation use that frame, and only unparented rig roots receive
the offset when the pose is written. Children inherit it from their parent.
Velocities survive a rebase. Native hosts
call `GraphPlayer::shift_world_origin(new_origin_minus_old)` before the next
world-space update. Real movement and teleports still use the owner transform.

## Spring and trail chains

`spring_chain` and `trail` follow through on a chain of 2–32 `joints` (parent to
child) of a rigged graph. Both simulate in world space, so motion of the rig's
pose and of its owner both make the chain lag, and both only rotate joints, so
bone lengths hold.

| Node | Parameters (default) |
| --- | --- |
| `spring_chain` | `stiffness` (80; 0–1000, pull to the animated shape per second squared), `damping` (0.1; 0–1, velocity lost per 1/60 s), `gravity` (`[0,-9.81,0]`, world), `angle_limit` (PI; from the animated bone), `radius` (0), `colliders` (at most 16), `weight` |
| `trail` | `delay` (0.1 s; 0–10, no overshoot), `weight` |

A collider is `{"center": [x,y,z], "radius": r}`, a capsule when it also has
`end`, in the frame of `joint` when given and else in skeleton space. Colliders
test joint positions. After a stalled correction the solver checks both sides
of a perpendicular plane, first within `angle_limit` and then beyond it.
If no sample clears every collider, it keeps the tested pose with the smallest
maximum penetration. An update simulates at most 0.1 s in steps of at most 1/120 s.
Each spring inherits its parent's simulated movement without adding it to the
spring's own velocity. The bones share the root's movement in proportion to
their lengths, so adding joints does not multiply the initial lag at the tip.
A chain root that moves further than twice the chain length in one update
restarts at the animated shape. Constraints apply on the first timed step,
after a restart and after blending at positive weights. Weight zero clears
the chain's state. Equal inputs give equal poses. Joint indices are checked
when the player loads the graph.

## Project integration

Attach the built-in component to an entity with Transform:

```json
"engine.AnimationGraphPlayer": {
  "version": 1,
  "data": {
    "graph": "locomotion",
    "rig": "character-model",
    "bindings": ["hip", "knee", "ankle"],
    "parameters": {"speed": 0.5}
  }
}
```

`rig` is optional for graphs without IK and required for IK graphs. It names an
existing imported `model` asset, not a second skeleton file format. An empty
binding list targets the owner. Otherwise the unique authored entity IDs
must match every clip's complete node list, as with `engine.AnimationPlayer`.
Prefab instantiation remaps these bindings. Project load validates graph assets
and their referenced animation assets. Runtime validates binding and parameter
compatibility. Native systems can edit `AnimationGraphPlayer.parameters` before
the animation stage. Changing the graph, rig, bindings or clip overrides rebuilds
the player. When rig and bindings match, the player keeps its original local rest
pose (`GraphPlayer::rest_pose`) for unkeyed channels. Parameter changes preserve
the player. File watching and hot reload are outside this component.

`clips` replaces animation assets for one player: `{"walk_clip": "limp_clip"}`
plays `limp_clip` wherever this player's graph names `walk_clip`. A key the graph
does not name is an error. Changing `clips` rebuilds the player.

`engine.AnimationPlayer` has `crossfade` seconds (default 0): a change of clip,
looping or speed blends from the displayed pose over that time. The rest pose is
the one found when the player first bound its targets, so switching clips does
not move it.

The graph writes its initial pose during startup, then evaluates before physics
and skinning on every runtime tick. Ragdolls consume its animation pose through
the existing animation/physics blending path. A target cannot have another graph,
clip player, physics body, navigation agent, crowd or remote network pose writer.
A remote replica cannot own a graph player. Existing
`SkinBinding` consumes the resulting transforms and deforms real mesh vertices
before extraction. Clip-player behavior remains available independently.

## Two-bone IK

Native `engine_animation::ik::{BendLimits, TwoBone}` operates on an existing
`Skeleton` and immutable local pose slice, returning a new pose. The graph node
uses the same solver; its indices refer to the complete bound model node list.
The middle joint must be the root's direct child and the end joint the middle's
direct child. Missing, repeated, out-of-range and disconnected indices fail.

Target and pole are **points in skeleton/model coordinates**, before any common
external scene anchor. The pole selects the plane and side of the middle joint.
The analytic solve rotates only the root and middle joints; local translations,
scales and the end's local orientation remain unchanged. Bone lengths come from
the incoming sampled pose. Unreachable targets clamp to its reachable range and
elbow bend limits (radians: zero is straight, PI is fully folded). Defaults are
0..PI. Constraints that collapse the end onto its root fail explicitly.

Weight is strictly 0..1. The full solve obeys the bend limits, then its two local
rotations blend with the input pose by quaternion slerp. Partial weight softens
the constraint influence; hard final-angle limits are claimed only at weight 1.
Weight zero disables directional solving but still validates topology, pose,
finite controls, scales and bone lengths. Other positive weights require a
noncoincident target and a pole not collinear with the root-to-target direction.
Ambiguous planes and zero-length bones return errors; no arbitrary pole axis is
invented. Segment lengths must exceed 1e-6 model units; nonzero-weight solves
also require root-to-target and projected-pole distances above 1e-6.
Chain and ancestor scales must be positive and uniform; reflected or
nonuniform scales are rejected instead of introducing shear. Finite transforms
and preserved segment lengths are checked on the result.

The project derives parent indices through the existing imported Skeleton
adapter and retains the **current validated bound local rest poses** when the
player is created. Component parameter overrides are validated and applied before
the first evaluation, so omitted zero vector defaults can be replaced by valid
authored target/pole points. Invalid effective controls still fail construction.
Bindings must cover every model node, including non-joint
ancestors, in source index order, and their ECS Parent links must match the
model. Model roots can have no external parent or share one common external
anchor. Different root anchors, omitted ancestors, unexpected bound parents,
missing anchors and nonuniform/reflected anchor ancestors fail. This preserves
one model coordinate frame: an anchor may translate, rotate or uniformly scale
the entire rig without changing IK target coordinates. Rig hierarchy is checked
again on every synchronization; reparenting an interior bone fails before the
next graph pose write. Asset file watching is not implied.

The two-bone solver is bounded and analytic. Iterative chains use `chain_ik` and
foot planting uses `humanoid_ik` (below). Ragdolls consume the result through the
same pre-physics pose path as other graph nodes.

## Verification

```text
cargo test -p engine-animation --locked
cargo test -p engine-project --test animation --test physics --locked -- animation_graph:: animation_ik:: skinning:: imported_animation:: physics_ragdoll::
cargo test -p engine-mcp --test graph --test state_tree --locked
cargo clippy -p engine-animation -p engine-project -p engine-mcp --all-targets --locked -- -D warnings
cargo fmt --all --check
```

The graph integration tests compare actual `GeometryOverride` vertices and frame
extraction, parameter updates, prefab copies, authority failures and animated
ragdoll behavior on substep frames. Native and authored IK tests also cover
reachable/unreachable targets, opposite poles, limits, weighted bone lengths,
non-joint ancestors, external anchors, prefab rig copies and invalid controls. They do not establish interactive editor UX or
GPU pixel output.
