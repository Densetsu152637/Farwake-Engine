//! Look-at, chain IK, twist, transform constraint and bone override nodes.
use super::filter::{
    Authored, Filter, FilterContext, Joint, Memory, Problem, Rig, Weight, direction, euler, finite,
    invalid, vector_parameter,
};
use crate::error::{Result, ensure};
use crate::ik::{ChainSettings, ChainSolver, MAX_CHAIN_ITERATIONS, MAX_CHAIN_JOINTS};
use crate::{LocalPose, Quat, Vec3};
use serde::Deserialize;
use serde_json::Value;
use std::{collections::BTreeSet, sync::Arc};

/// Most weighted sources of one look-at or constraint node.
pub const MAX_CONSTRAINT_SOURCES: usize = 8;
/// Most twist joints of one twist node.
pub const MAX_TWIST_JOINTS: usize = 16;

/// Compiles the node types of this module; `None` for any other type.
pub(super) fn compile(
    node_type: &str,
    authored: &Authored<'_>,
) -> Option<Result<Arc<dyn Filter>, Problem>> {
    Some(match node_type {
        "look_at" => LookAt::compile(authored),
        "chain_ik" => ChainIk::compile(authored),
        "twist" => Twist::compile(authored),
        "position_constraint" => Constraint::compile(authored, Channels::Position),
        "rotation_constraint" => Constraint::compile(authored, Channels::Rotation),
        "parent_constraint" => Constraint::compile(authored, Channels::Parent),
        "bone_override" => Override::compile(authored),
        "humanoid_ik" => super::humanoid::Humanoid::compile(authored),
        "spring_chain" => super::springs::FollowChain::spring(authored),
        "trail" => super::springs::FollowChain::trail(authored),
        _ => return None,
    })
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceDocument {
    joint: Option<usize>,
    position: Option<String>,
    rotation: Option<String>,
    weight: Option<Value>,
    #[serde(default)]
    offset: [f32; 3],
    #[serde(default)]
    rotation_offset: [f32; 3],
}
/// Where a source's transform comes from.
#[derive(Debug)]
enum Origin {
    Joint(usize),
    Parameters {
        position: Option<String>,
        rotation: Option<String>,
    },
}
#[derive(Debug)]
struct Source {
    origin: Origin,
    weight: Weight,
    offset: Vec3,
    rotation_offset: Quat,
}
fn sources(
    authored: &Authored<'_>,
    name: &str,
    position: bool,
    rotation: bool,
) -> Result<Vec<Source>, Problem> {
    let documents: Vec<SourceDocument> = authored.parsed(name)?;
    if documents.len() > MAX_CONSTRAINT_SOURCES {
        return Err(Problem::Limit("too many constraint sources".into()));
    }
    if documents.is_empty() {
        return Err(invalid("at least one source is required"));
    }
    documents
        .into_iter()
        .map(|d| {
            let origin = match (d.joint, &d.position, &d.rotation) {
                (Some(joint), None, None) => Origin::Joint(joint),
                (None, p, r) if p.is_some() == position && r.is_some() == rotation => {
                    Origin::Parameters {
                        position: p.as_deref().map(|v| authored.vector(v)).transpose()?,
                        rotation: r.as_deref().map(|v| authored.vector(v)).transpose()?,
                    }
                }
                _ => {
                    return Err(invalid(
                        "a source is a joint, or the vec3 variables this node blends",
                    ));
                }
            };
            Ok(Source {
                origin,
                weight: authored.weight(d.weight.as_ref())?,
                offset: finite(d.offset)?,
                rotation_offset: euler(finite(d.rotation_offset)?),
            })
        })
        .collect()
}
/// The weighted mean transform of the sources and their total weight.
fn blend_sources(
    sources: &[Source],
    context: &FilterContext<'_>,
    pose: &[LocalPose],
) -> Result<Option<(Vec3, Quat, f32)>> {
    let (mut position, mut rotation, mut total) = (Vec3::ZERO, Quat::IDENTITY, 0.);
    for source in sources {
        let weight = source.weight.get(context.parameters);
        if weight <= 0. {
            continue;
        }
        let (at, facing) = match &source.origin {
            Origin::Joint(joint) => {
                let joint = context.rig.global(pose, *joint)?;
                (joint.position, joint.rotation)
            }
            Origin::Parameters { position, rotation } => (
                position
                    .as_deref()
                    .map_or(Vec3::ZERO, |v| vector_parameter(context.parameters, v)),
                rotation.as_deref().map_or(Quat::IDENTITY, |v| {
                    euler(vector_parameter(context.parameters, v))
                }),
            ),
        };
        total += weight;
        let share = weight / total;
        position = position.lerp(at + facing * source.offset, share);
        rotation = rotation
            .slerp((facing * source.rotation_offset).normalize(), share)
            .normalize();
    }
    Ok((total > 0.).then_some((position, rotation, total)))
}
fn source_weights(sources: &[Source]) -> impl Iterator<Item = &str> {
    sources.iter().filter_map(|s| s.weight.variable())
}
fn source_joints(sources: &[Source]) -> impl Iterator<Item = usize> {
    sources.iter().filter_map(|s| match s.origin {
        Origin::Joint(joint) => Some(joint),
        Origin::Parameters { .. } => None,
    })
}

/// Turns one joint's local `axis` toward the weighted mean of its targets.
#[derive(Debug)]
pub(super) struct LookAt {
    joint: usize,
    axis: Vec3,
    limit: f32,
    targets: Vec<Source>,
    weight: Weight,
}
impl LookAt {
    fn compile(authored: &Authored<'_>) -> Result<Arc<dyn Filter>, Problem> {
        let limit: f32 = authored.parsed("limit")?;
        if !limit.is_finite() || !(0.0..=std::f32::consts::PI).contains(&limit) {
            return Err(invalid("look-at limit must be in 0..PI radians"));
        }
        Ok(Arc::new(Self {
            joint: authored.parsed("joint")?,
            axis: direction(authored.parsed("axis")?)?,
            limit,
            targets: sources(authored, "targets", true, false)?,
            weight: authored.weight(authored.params.get("weight"))?,
        }))
    }
    /// Turns `joint` of `pose` toward `target`, at most `limit` radians from its input
    /// orientation, then by `weight`. A target on the joint changes nothing.
    pub fn aim(
        rig: Rig<'_>,
        pose: &mut [LocalPose],
        joint: usize,
        axis: Vec3,
        target: Vec3,
        limit: f32,
        weight: f32,
    ) -> Result<()> {
        let parent = rig.parent_of(pose, joint)?;
        let current = parent.child(&pose[joint])?;
        let Some(desired) = (target - current.position).try_normalize() else {
            return Ok(());
        };
        let forward = (current.rotation * axis).normalize();
        let (turn_axis, angle) = Quat::from_rotation_arc(forward, desired).to_axis_angle();
        let turn = Quat::from_axis_angle(turn_axis, angle.min(limit) * weight);
        pose[joint].rotation = parent.local_rotation((turn * current.rotation).normalize());
        Ok(())
    }
}
impl Filter for LookAt {
    fn bind(&self, _: Rig<'_>, rest: &[LocalPose]) -> Result<()> {
        Rig::check(&[self.joint], rest.len())?;
        Rig::check(
            &source_joints(&self.targets).collect::<Vec<_>>(),
            rest.len(),
        )
    }
    fn weights(&self) -> Vec<&str> {
        source_weights(&self.targets)
            .chain(self.weight.variable())
            .collect()
    }
    fn apply(
        &self,
        context: &FilterContext<'_>,
        pose: &mut [LocalPose],
        _: &mut Memory,
    ) -> Result<()> {
        let weight = self.weight.get(context.parameters);
        if weight <= 0. {
            return Ok(());
        }
        let Some((target, _, total)) = blend_sources(&self.targets, context, pose)? else {
            return Ok(());
        };
        Self::aim(
            context.rig,
            pose,
            self.joint,
            self.axis,
            target,
            self.limit,
            weight * total.min(1.),
        )
    }
}

#[derive(Debug)]
struct ChainIk {
    joints: Vec<usize>,
    target: String,
    weight: Weight,
    settings: ChainSettings,
}
impl ChainIk {
    fn compile(authored: &Authored<'_>) -> Result<Arc<dyn Filter>, Problem> {
        let joints: Vec<usize> = authored.parsed("joints")?;
        let iterations: u32 = authored.parsed("iterations")?;
        if joints.len() > MAX_CHAIN_JOINTS || iterations > MAX_CHAIN_ITERATIONS {
            return Err(Problem::Limit("chain IK joint or iteration limit".into()));
        }
        if joints.len() < 2 || joints.iter().collect::<BTreeSet<_>>().len() != joints.len() {
            return Err(invalid("chain IK needs two or more distinct joints"));
        }
        let solver: ChainSolver = authored.parsed("solver")?;
        let settings = ChainSettings::new(solver, iterations, authored.parsed("tolerance")?)
            .map_err(|e| invalid(e.to_string()))?;
        let target: String = authored.parsed("target")?;
        Ok(Arc::new(Self {
            joints,
            target: authored.vector(&target)?,
            weight: authored.weight(authored.params.get("weight"))?,
            settings,
        }))
    }
}
impl Filter for ChainIk {
    fn bind(&self, rig: Rig<'_>, rest: &[LocalPose]) -> Result<()> {
        rig.check_chain(&self.joints, rest.len())
    }
    fn weights(&self) -> Vec<&str> {
        self.weight.variable().into_iter().collect()
    }
    fn requires_skeleton(&self) -> bool {
        true
    }
    fn apply(
        &self,
        context: &FilterContext<'_>,
        pose: &mut [LocalPose],
        _: &mut Memory,
    ) -> Result<()> {
        let weight = self.weight.get(context.parameters);
        if weight <= 0. {
            return Ok(());
        }
        let skeleton = context.rig.0;
        ensure!(skeleton.is_some(), "chain IK requires a Skeleton");
        let Some(skeleton) = skeleton else {
            return Ok(());
        };
        let solved = crate::ik::solve_chain(
            skeleton,
            pose,
            &self.joints,
            vector_parameter(context.parameters, &self.target),
            self.settings,
        )?;
        for &joint in &self.joints {
            pose[joint].rotation = pose[joint]
                .rotation
                .slerp(solved.pose[joint].rotation, weight)
                .normalize();
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TwistJoint {
    joint: usize,
    fraction: f32,
}
/// Spreads the roll of `source` about `axis`, measured from rest, over twist joints.
#[derive(Debug)]
struct Twist {
    source: usize,
    axis: Vec3,
    joints: Vec<(usize, f32)>,
    weight: Weight,
}
impl Twist {
    fn compile(authored: &Authored<'_>) -> Result<Arc<dyn Filter>, Problem> {
        let documents: Vec<TwistJoint> = authored.parsed("joints")?;
        if documents.len() > MAX_TWIST_JOINTS {
            return Err(Problem::Limit("too many twist joints".into()));
        }
        if documents.is_empty()
            || !documents
                .iter()
                .all(|j| j.fraction.is_finite() && (-1.0..=1.).contains(&j.fraction))
        {
            return Err(invalid("twist joints need fractions in -1..1"));
        }
        Ok(Arc::new(Self {
            source: authored.parsed("source")?,
            axis: direction(authored.parsed("axis")?)?,
            joints: documents
                .into_iter()
                .map(|j| (j.joint, j.fraction))
                .collect(),
            weight: authored.weight(authored.params.get("weight"))?,
        }))
    }
}
impl Filter for Twist {
    fn bind(&self, _: Rig<'_>, rest: &[LocalPose]) -> Result<()> {
        let mut joints: Vec<_> = self.joints.iter().map(|j| j.0).collect();
        joints.push(self.source);
        Rig::check(&joints, rest.len())
    }
    fn weights(&self) -> Vec<&str> {
        self.weight.variable().into_iter().collect()
    }
    fn apply(
        &self,
        context: &FilterContext<'_>,
        pose: &mut [LocalPose],
        _: &mut Memory,
    ) -> Result<()> {
        let weight = self.weight.get(context.parameters);
        if weight <= 0. {
            return Ok(());
        }
        let rest = context.rest[self.source].rotation;
        let delta = (rest.conjugate() * pose[self.source].rotation).normalize();
        let along = self.axis * Vec3::new(delta.x, delta.y, delta.z).dot(self.axis);
        // A half turn of pure swing leaves no defined roll.
        if along.length_squared() + delta.w * delta.w < 1e-12 {
            return Ok(());
        }
        let mut roll = Quat::from_xyzw(along.x, along.y, along.z, delta.w).normalize();
        if roll.w < 0. {
            roll = -roll;
        }
        for &(joint, fraction) in &self.joints {
            let angle = 2.
                * Vec3::new(roll.x, roll.y, roll.z)
                    .dot(self.axis)
                    .atan2(roll.w);
            let part = Quat::from_axis_angle(self.axis, angle * fraction * weight);
            pose[joint].rotation = (pose[joint].rotation * part).normalize();
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Channels {
    Position,
    Rotation,
    Parent,
}
#[derive(Debug)]
struct Constraint {
    joint: usize,
    channels: Channels,
    sources: Vec<Source>,
    weight: Weight,
}
impl Constraint {
    fn compile(authored: &Authored<'_>, channels: Channels) -> Result<Arc<dyn Filter>, Problem> {
        Ok(Arc::new(Self {
            joint: authored.parsed("joint")?,
            channels,
            sources: sources(
                authored,
                "sources",
                channels != Channels::Rotation,
                channels != Channels::Position,
            )?,
            weight: authored.weight(authored.params.get("weight"))?,
        }))
    }
}
impl Filter for Constraint {
    fn bind(&self, _: Rig<'_>, rest: &[LocalPose]) -> Result<()> {
        let mut joints: Vec<_> = source_joints(&self.sources).collect();
        joints.push(self.joint);
        Rig::check(&joints, rest.len())
    }
    fn weights(&self) -> Vec<&str> {
        source_weights(&self.sources)
            .chain(self.weight.variable())
            .collect()
    }
    fn apply(
        &self,
        context: &FilterContext<'_>,
        pose: &mut [LocalPose],
        _: &mut Memory,
    ) -> Result<()> {
        let weight = self.weight.get(context.parameters);
        if weight <= 0. {
            return Ok(());
        }
        let Some((position, rotation, total)) = blend_sources(&self.sources, context, pose)? else {
            return Ok(());
        };
        let amount = weight * total.min(1.);
        let parent: Joint = context.rig.parent_of(pose, self.joint)?;
        let current = parent.child(&pose[self.joint])?;
        if self.channels != Channels::Rotation {
            let blended = current.position.lerp(position, amount);
            pose[self.joint].translation = parent.local_position(blended);
        }
        if self.channels != Channels::Position {
            let blended = current.rotation.slerp(rotation, amount).normalize();
            pose[self.joint].rotation = parent.local_rotation(blended);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Operation {
    Set,
    Offset,
    Copy,
}
/// Sets, offsets or copies the local channels of one joint.
#[derive(Debug)]
struct Override {
    joint: usize,
    operation: Operation,
    source: Option<usize>,
    translation: Option<String>,
    rotation: Option<String>,
    scale: Option<String>,
    weight: Weight,
}
impl Override {
    fn compile(authored: &Authored<'_>) -> Result<Arc<dyn Filter>, Problem> {
        let operation: Operation = authored.parsed("operation")?;
        let variable = |name: &str| {
            authored
                .parsed::<Option<String>>(name)?
                .map(|v| authored.vector(&v))
                .transpose()
        };
        let source: Option<usize> = authored.parsed("source")?;
        let translation = variable("translation")?;
        let rotation = variable("rotation")?;
        let scale = variable("scale")?;
        let channels = translation.is_some() || rotation.is_some() || scale.is_some();
        if (operation == Operation::Copy) != source.is_some() || (source.is_none() != channels) {
            return Err(invalid(
                "copy takes a source joint; set and offset take channel variables",
            ));
        }
        Ok(Arc::new(Self {
            joint: authored.parsed("joint")?,
            operation,
            source,
            translation,
            rotation,
            scale,
            weight: authored.weight(authored.params.get("weight"))?,
        }))
    }
}
impl Filter for Override {
    fn bind(&self, _: Rig<'_>, rest: &[LocalPose]) -> Result<()> {
        let mut joints = vec![self.joint];
        joints.extend(self.source);
        Rig::check(&joints, rest.len())
    }
    fn weights(&self) -> Vec<&str> {
        self.weight.variable().into_iter().collect()
    }
    fn apply(
        &self,
        context: &FilterContext<'_>,
        pose: &mut [LocalPose],
        _: &mut Memory,
    ) -> Result<()> {
        let weight = self.weight.get(context.parameters);
        if weight <= 0. {
            return Ok(());
        }
        let current = pose[self.joint];
        let mut target = current;
        let value = |name: &Option<String>| {
            name.as_deref()
                .map(|v| vector_parameter(context.parameters, v))
        };
        match (self.operation, self.source) {
            (Operation::Copy, Some(source)) => target = pose[source],
            (Operation::Set, _) => {
                if let Some(v) = value(&self.translation) {
                    target.translation = v;
                }
                if let Some(v) = value(&self.rotation) {
                    target.rotation = euler(v);
                }
                if let Some(v) = value(&self.scale) {
                    target.scale = v;
                }
            }
            _ => {
                if let Some(v) = value(&self.translation) {
                    target.translation += v;
                }
                if let Some(v) = value(&self.rotation) {
                    target.rotation = (target.rotation * euler(v)).normalize();
                }
                if let Some(v) = value(&self.scale) {
                    target.scale *= v;
                }
            }
        }
        let blended = LocalPose {
            translation: current.translation.lerp(target.translation, weight),
            rotation: current.rotation.slerp(target.rotation, weight).normalize(),
            scale: current.scale.lerp(target.scale, weight),
        };
        blended.validate()?;
        pose[self.joint] = blended;
        Ok(())
    }
}
