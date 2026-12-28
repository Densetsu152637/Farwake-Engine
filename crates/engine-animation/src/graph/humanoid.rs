//! Humanoid hand, foot and gaze goals with ground placement and foot locking.
use super::constraints::LookAt;
use super::filter::{
    Authored, Filter, FilterContext, GroundHit, Joint, Memory, Problem, Rig, Weight, direction,
    euler, invalid, vector_parameter,
};
use crate::error::{Result, ensure};
use crate::ik::{BendLimits, TwoBone};
use crate::{LocalPose, Quat, Vec3};
use serde::Deserialize;
use std::sync::Arc;

const LIMBS: [&str; 4] = ["left_hand", "right_hand", "left_foot", "right_foot"];
/// Index of the first foot in [`LIMBS`].
const FEET: usize = 2;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition {
    pelvis: Option<usize>,
    head: Option<usize>,
    left_hand: Option<[usize; 3]>,
    right_hand: Option<[usize; 3]>,
    left_foot: Option<[usize; 3]>,
    right_foot: Option<[usize; 3]>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GoalDocument {
    position: String,
    rotation: Option<String>,
    hint: Option<String>,
    weight: Option<serde_json::Value>,
}
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct GoalsDocument {
    left_hand: Option<GoalDocument>,
    right_hand: Option<GoalDocument>,
    left_foot: Option<GoalDocument>,
    right_foot: Option<GoalDocument>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GazeDocument {
    target: String,
    weight: Option<serde_json::Value>,
    limit: Option<f32>,
    axis: Option<[f32; 3]>,
}
fn default_ray_start() -> f32 {
    0.5
}
fn default_ray_length() -> f32 {
    0.5
}
fn default_max_pelvis() -> f32 {
    0.3
}
fn default_max_slope() -> f32 {
    std::f32::consts::FRAC_PI_3
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GroundingDocument {
    #[serde(default = "default_ray_start")]
    ray_start: f32,
    #[serde(default = "default_ray_length")]
    ray_length: f32,
    #[serde(default = "default_max_pelvis")]
    max_pelvis: f32,
    #[serde(default = "default_max_slope")]
    max_slope: f32,
    weight: Option<serde_json::Value>,
    left_lock: Option<String>,
    right_lock: Option<String>,
}
#[derive(Debug)]
struct Goal {
    position: String,
    rotation: Option<String>,
    hint: Option<String>,
    weight: Weight,
}
#[derive(Debug)]
struct Gaze {
    target: String,
    weight: Weight,
    limit: f32,
    axis: Vec3,
}
#[derive(Debug)]
struct Grounding {
    ray_start: f32,
    ray_length: f32,
    max_pelvis: f32,
    max_slope: f32,
    weight: Weight,
    locks: [Option<String>; 2],
}
/// The `humanoid_ik` node: a named chain definition, goals for it, gaze and grounding.
#[derive(Debug)]
pub(super) struct Humanoid {
    pelvis: Option<usize>,
    head: Option<usize>,
    chains: [Option<[usize; 3]>; 4],
    goals: [Option<Goal>; 4],
    gaze: Option<Gaze>,
    grounding: Option<Grounding>,
}
/// Where a grounded foot goes, in skeleton space.
#[derive(Clone, Copy)]
struct Plant {
    position: Vec3,
    rotation: Quat,
}
impl Humanoid {
    pub(super) fn compile(authored: &Authored<'_>) -> Result<Arc<dyn Filter>, Problem> {
        let definition: Definition = authored.parsed("definition")?;
        let goals: Option<GoalsDocument> = authored.parsed("goals")?;
        let goals = goals.unwrap_or_default();
        let gaze: Option<GazeDocument> = authored.parsed("gaze")?;
        let grounding: Option<GroundingDocument> = authored.parsed("grounding")?;
        let chains = [
            definition.left_hand,
            definition.right_hand,
            definition.left_foot,
            definition.right_foot,
        ];
        let mut compiled: [Option<Goal>; 4] = Default::default();
        for (i, goal) in [
            goals.left_hand,
            goals.right_hand,
            goals.left_foot,
            goals.right_foot,
        ]
        .into_iter()
        .enumerate()
        {
            let Some(goal) = goal else { continue };
            if chains[i].is_none() {
                return Err(invalid(format!(
                    "goal for {} without a chain in the definition",
                    LIMBS[i]
                )));
            }
            compiled[i] = Some(goal.compile(authored)?);
        }
        let gaze = gaze.map(|g| g.compile(authored)).transpose()?;
        if gaze.is_some() && definition.head.is_none() {
            return Err(invalid("gaze needs a head in the definition"));
        }
        let grounding = grounding.map(|g| g.compile(authored)).transpose()?;
        if grounding.is_some()
            && (definition.pelvis.is_none() || chains[FEET..].iter().all(Option::is_none))
        {
            return Err(invalid("grounding needs a pelvis and a foot chain"));
        }
        Ok(Arc::new(Self {
            pelvis: definition.pelvis,
            head: definition.head,
            chains,
            goals: compiled,
            gaze,
            grounding,
        }))
    }
}
impl GoalDocument {
    fn compile(self, authored: &Authored<'_>) -> Result<Goal, Problem> {
        let optional = |name: Option<String>| name.map(|v| authored.vector(&v)).transpose();
        Ok(Goal {
            position: authored.vector(&self.position)?,
            rotation: optional(self.rotation)?,
            hint: optional(self.hint)?,
            weight: authored.weight(self.weight.as_ref())?,
        })
    }
}
impl GazeDocument {
    fn compile(self, authored: &Authored<'_>) -> Result<Gaze, Problem> {
        let limit = self.limit.unwrap_or(std::f32::consts::FRAC_PI_2);
        if !(0.0..=std::f32::consts::PI).contains(&limit) {
            return Err(invalid("gaze limit must be in 0..PI radians"));
        }
        Ok(Gaze {
            target: authored.vector(&self.target)?,
            weight: authored.weight(self.weight.as_ref())?,
            limit,
            axis: direction(self.axis.unwrap_or([0., 0., 1.]))?,
        })
    }
}
impl GroundingDocument {
    fn compile(self, authored: &Authored<'_>) -> Result<Grounding, Problem> {
        let distance = |v: f32| v.is_finite() && (0.0..=100.).contains(&v);
        if ![self.ray_start, self.ray_length, self.max_pelvis]
            .into_iter()
            .all(distance)
            || self.ray_start + self.ray_length <= 0.
            || !(0.0..=std::f32::consts::FRAC_PI_2).contains(&self.max_slope)
        {
            return Err(invalid("grounding distances or slope out of range"));
        }
        let flag = |name: Option<String>| name.map(|v| authored.flag(&v)).transpose();
        Ok(Grounding {
            ray_start: self.ray_start,
            ray_length: self.ray_length,
            max_pelvis: self.max_pelvis,
            max_slope: self.max_slope,
            weight: authored.weight(self.weight.as_ref())?,
            locks: [flag(self.left_lock)?, flag(self.right_lock)?],
        })
    }
}
/// The global transform of `joint`.
fn global(rig: Rig<'_>, pose: &[LocalPose], joint: usize) -> Result<Joint> {
    rig.global(pose, joint)
}
/// Sets a joint's skeleton-space rotation, blended by `weight`.
fn orient(
    rig: Rig<'_>,
    pose: &mut [LocalPose],
    joint: usize,
    rotation: Quat,
    weight: f32,
) -> Result<()> {
    let parent = rig.parent_of(pose, joint)?;
    let current = parent.child(&pose[joint])?.rotation;
    pose[joint].rotation = parent.local_rotation(current.slerp(rotation, weight).normalize());
    Ok(())
}
impl Humanoid {
    /// Whether an authored goal drives this limb in this update.
    fn has_goal(&self, context: &FilterContext<'_>, limb: usize) -> bool {
        self.goals[limb]
            .as_ref()
            .is_some_and(|goal| goal.weight.get(context.parameters) > 0.)
    }
    /// Two-bone solve of one limb toward a point, bending toward `hint` or as animated.
    fn reach(
        &self,
        context: &FilterContext<'_>,
        pose: &mut [LocalPose],
        limb: usize,
        target: Vec3,
        hint: Option<Vec3>,
        weight: f32,
    ) -> Result<()> {
        let (Some(chain), Some(skeleton)) = (self.chains[limb], context.rig.0) else {
            return Ok(());
        };
        let [root, mid, end] = chain;
        let root = global(context.rig, pose, root)?.position;
        let mid = global(context.rig, pose, mid)?.position;
        let end = global(context.rig, pose, end)?.position;
        let Some(toward) = (target - root).try_normalize() else {
            return Ok(());
        };
        // Knees bend forward and elbows backward when the animation leaves them straight.
        let straight = if limb >= FEET { Vec3::Z } else { -Vec3::Z };
        let animated = mid + (mid - (root + end) * 0.5);
        let bends = |point: &Vec3| (*point - root).reject_from_normalized(toward).length() > 1e-4;
        let pole = [
            hint,
            Some(animated),
            Some(root + straight),
            Some(root + toward.any_orthonormal_vector()),
        ]
        .into_iter()
        .flatten()
        .find(bends)
        .unwrap_or(root + toward.any_orthonormal_vector());
        let solver = TwoBone::new(skeleton, chain, BendLimits::default())?;
        let solved = solver.solve(skeleton, pose, target, pole, weight)?;
        pose.copy_from_slice(&solved);
        Ok(())
    }
    /// Finds where each foot belongs on the ground. A foot with no hit and no lock gets no
    /// plant and keeps its animated pose.
    fn plants(
        &self,
        grounding: &Grounding,
        context: &FilterContext<'_>,
        pose: &[LocalPose],
        memory: &mut Memory,
    ) -> Result<[Option<(Plant, Vec3)>; 2]> {
        let inverse = context.world.inverse();
        let Some(up) = inverse.transform_vector3(Vec3::Y).try_normalize() else {
            return Ok([None; 2]);
        };
        let (_, turn, _) = context.world.to_scale_rotation_translation();
        let mut plants = [None; 2];
        for (side, plant) in plants.iter_mut().enumerate() {
            if self.has_goal(context, FEET + side) {
                // An explicit goal takes ownership until released. A stale lock must
                // not pull the foot back to the surface it was lifted from.
                memory.locks[side] = None;
                continue;
            }
            let Some([_, _, ankle]) = self.chains[FEET + side] else {
                continue;
            };
            let ankle = global(context.rig, pose, ankle)?;
            // Traced even while locked, so a host sees the same traces in every update.
            let hit = context.ground.and_then(|probe| {
                probe(
                    ankle.position + up * grounding.ray_start,
                    -up,
                    grounding.ray_start + grounding.ray_length,
                )
            });
            let locked = grounding.locks[side]
                .as_ref()
                .is_some_and(|flag| context.parameters[flag].as_bool() == Some(true));
            if !locked {
                memory.locks[side] = None;
            }
            let held = memory.locks[side].map(|(position, rotation)| Plant {
                position: inverse.transform_point3(position),
                rotation: (turn.conjugate() * rotation).normalize(),
            });
            let found = held.or_else(|| {
                hit.filter(|hit| usable(hit, up, grounding.max_slope))
                    .map(|hit| Plant {
                        position: ankle.position + up * hit.position.dot(up),
                        rotation: (Quat::from_rotation_arc(up, hit.normal.normalize())
                            * ankle.rotation)
                            .normalize(),
                    })
            });
            let found = found.or_else(|| {
                locked.then_some(Plant {
                    position: ankle.position,
                    rotation: ankle.rotation,
                })
            });
            // A binding evaluation takes no time and may not know the world yet, so only a
            // timed update captures the lock.
            if locked
                && context.dt > 0.
                && memory.locks[side].is_none()
                && let Some(found) = found
            {
                memory.locks[side] = Some((
                    context.world.transform_point3(found.position),
                    (turn * found.rotation).normalize(),
                ));
            }
            *plant = found.map(|found| (found, up));
        }
        Ok(plants)
    }
    fn ground(
        &self,
        context: &FilterContext<'_>,
        pose: &mut [LocalPose],
        memory: &mut Memory,
    ) -> Result<()> {
        let (Some(grounding), Some(pelvis)) = (&self.grounding, self.pelvis) else {
            return Ok(());
        };
        let weight = grounding.weight.get(context.parameters);
        if weight <= 0. {
            memory.locks = Default::default();
            return Ok(());
        }
        let plants = self.plants(grounding, context, pose, memory)?;
        // The pelvis only ever lowers, to the lowest foot, within the authored limit.
        let mut lower: Option<(f32, Vec3)> = None;
        for (side, plant) in plants.iter().enumerate() {
            let (Some((plant, up)), Some([_, _, ankle])) = (plant, self.chains[FEET + side]) else {
                continue;
            };
            let delta = (plant.position - global(context.rig, pose, ankle)?.position).dot(*up);
            if lower.is_none_or(|(current, _)| delta < current) {
                lower = Some((delta, *up));
            }
        }
        // Feet that nothing places keep their animated pose when the pelvis drops.
        let mut animated = [None; 2];
        if let Some((delta, up)) = lower {
            let offset = delta.clamp(-grounding.max_pelvis, 0.) * weight;
            if offset < 0. {
                for (side, foot) in animated.iter_mut().enumerate() {
                    let Some([_, _, ankle]) = self.chains[FEET + side] else {
                        continue;
                    };
                    if plants[side].is_none() && !self.has_goal(context, FEET + side) {
                        let ankle = global(context.rig, pose, ankle)?;
                        *foot = Some((ankle.position, ankle.rotation));
                    }
                }
            }
            let parent = context.rig.parent_of(pose, pelvis)?;
            let position = parent.child(&pose[pelvis])?.position;
            pose[pelvis].translation = parent.local_position(position + up * offset);
        }
        for (side, foot) in animated.into_iter().enumerate() {
            let (Some((position, rotation)), Some([_, _, ankle])) =
                (foot, self.chains[FEET + side])
            else {
                continue;
            };
            self.reach(context, pose, FEET + side, position, None, 1.)?;
            orient(context.rig, pose, ankle, rotation, 1.)?;
        }
        for (side, plant) in plants.iter().enumerate() {
            let (Some((plant, _)), Some([_, _, ankle])) = (plant, self.chains[FEET + side]) else {
                continue;
            };
            self.reach(context, pose, FEET + side, plant.position, None, weight)?;
            orient(context.rig, pose, ankle, plant.rotation, weight)?;
        }
        Ok(())
    }
}
fn usable(hit: &GroundHit, up: Vec3, max_slope: f32) -> bool {
    hit.position.is_finite()
        && hit
            .normal
            .try_normalize()
            .is_some_and(|normal| normal.angle_between(up) <= max_slope + 1e-4)
}
impl Filter for Humanoid {
    fn bind(&self, rig: Rig<'_>, rest: &[LocalPose]) -> Result<()> {
        let singles: Vec<usize> = self.pelvis.into_iter().chain(self.head).collect();
        Rig::check(&singles, rest.len())?;
        for chain in self.chains.iter().flatten() {
            rig.check_chain(chain, rest.len())?;
        }
        ensure!(rig.0.is_some(), "humanoid IK requires a Skeleton");
        Ok(())
    }
    fn weights(&self) -> Vec<&str> {
        self.goals
            .iter()
            .flatten()
            .map(|goal| &goal.weight)
            .chain(self.gaze.iter().map(|gaze| &gaze.weight))
            .chain(self.grounding.iter().map(|grounding| &grounding.weight))
            .filter_map(Weight::variable)
            .collect()
    }
    fn requires_skeleton(&self) -> bool {
        true
    }
    fn uses_world_space(&self) -> bool {
        self.grounding.is_some()
    }
    fn apply(
        &self,
        context: &FilterContext<'_>,
        pose: &mut [LocalPose],
        memory: &mut Memory,
    ) -> Result<()> {
        self.ground(context, pose, memory)?;
        for (limb, goal) in self.goals.iter().enumerate() {
            let (Some(goal), Some([_, _, end])) = (goal, self.chains[limb]) else {
                continue;
            };
            let weight = goal.weight.get(context.parameters);
            if weight <= 0. {
                continue;
            }
            let value = |name: &String| vector_parameter(context.parameters, name);
            self.reach(
                context,
                pose,
                limb,
                value(&goal.position),
                goal.hint.as_ref().map(value),
                weight,
            )?;
            if let Some(rotation) = &goal.rotation {
                orient(context.rig, pose, end, euler(value(rotation)), weight)?;
            }
        }
        if let (Some(gaze), Some(head)) = (&self.gaze, self.head) {
            let weight = gaze.weight.get(context.parameters);
            if weight > 0. {
                let target = vector_parameter(context.parameters, &gaze.target);
                LookAt::aim(
                    context.rig,
                    pose,
                    head,
                    gaze.axis,
                    target,
                    gaze.limit,
                    weight,
                )?;
            }
        }
        Ok(())
    }
}
