//! The shape of a pose filter node and the rig helpers the filters share.
use super::transition::LIMIT_CODE;
use crate::error::{Result, ensure};
use crate::{LocalPose, Quat, Skeleton, Vec3};
use engine_graph::GraphDiagnostic;
use glam::{EulerRot, Mat4};
use serde_json::Value;
use std::{collections::BTreeMap, fmt};

/// Why a filter node was rejected at compile time.
pub(super) enum Problem {
    Invalid(String),
    Limit(String),
}
impl Problem {
    pub fn diagnostic(self, path: &str) -> GraphDiagnostic {
        match self {
            Self::Invalid(message) => {
                GraphDiagnostic::new("animation.graph.invalid", path, message)
            }
            Self::Limit(message) => GraphDiagnostic::new(LIMIT_CODE, path, message),
        }
    }
}
pub(super) fn invalid(message: impl Into<String>) -> Problem {
    Problem::Invalid(message.into())
}
/// Authored params of one node and the graph's variable defaults.
pub(super) struct Authored<'a> {
    pub params: &'a BTreeMap<String, Value>,
    pub variables: &'a BTreeMap<String, Value>,
}
impl Authored<'_> {
    pub fn parsed<T: serde::de::DeserializeOwned>(&self, name: &str) -> Result<T, Problem> {
        serde_json::from_value(self.params.get(name).cloned().unwrap_or(Value::Null))
            .map_err(|e| invalid(format!("{name}: {e}")))
    }
    /// The name of a vec3 variable.
    pub fn vector(&self, name: &str) -> Result<String, Problem> {
        if !self.variables.get(name).is_some_and(Value::is_array) {
            return Err(invalid(format!("vec3 variable required: {name}")));
        }
        Ok(name.to_owned())
    }
    /// The name of a bool variable.
    pub fn flag(&self, name: &str) -> Result<String, Problem> {
        if !self.variables.get(name).is_some_and(Value::is_boolean) {
            return Err(invalid(format!("bool variable required: {name}")));
        }
        Ok(name.to_owned())
    }
    /// A weight: a constant in 0..1 or a float variable that defaults to one.
    pub fn weight(&self, value: Option<&Value>) -> Result<Weight, Problem> {
        let unit = |v: f64| (0.0..=1.).contains(&v);
        match value {
            None | Some(Value::Null) => Ok(Weight::Constant(1.)),
            Some(Value::String(name))
                if self
                    .variables
                    .get(name)
                    .and_then(Value::as_f64)
                    .is_some_and(unit) =>
            {
                Ok(Weight::Variable(name.clone()))
            }
            Some(Value::Number(n)) if n.as_f64().is_some_and(unit) => {
                Ok(Weight::Constant(n.as_f64().unwrap_or_default() as f32))
            }
            _ => Err(invalid(
                "a weight is a number in 0..1 or a float variable with such a default",
            )),
        }
    }
}
/// A finite authored vector.
pub(super) fn finite(value: [f32; 3]) -> Result<Vec3, Problem> {
    let value = Vec3::from_array(value);
    if !value.is_finite() {
        return Err(invalid("nonfinite vector"));
    }
    Ok(value)
}
/// A finite authored direction, normalized.
pub(super) fn direction(value: [f32; 3]) -> Result<Vec3, Problem> {
    finite(value)?
        .try_normalize()
        .ok_or_else(|| invalid("an axis must not be zero"))
}
#[derive(Clone, Debug)]
pub(super) enum Weight {
    Constant(f32),
    Variable(String),
}
impl Weight {
    pub fn get(&self, parameters: &BTreeMap<String, Value>) -> f32 {
        match self {
            Self::Constant(value) => *value,
            Self::Variable(name) => parameters[name].as_f64().unwrap_or_default() as f32,
        }
    }
    pub fn variable(&self) -> Option<&str> {
        match self {
            Self::Constant(_) => None,
            Self::Variable(name) => Some(name),
        }
    }
}
pub(super) fn vector_parameter(parameters: &BTreeMap<String, Value>, name: &str) -> Vec3 {
    let value = &parameters[name];
    Vec3::from_array(std::array::from_fn(|i| {
        value[i].as_f64().unwrap_or_default() as f32
    }))
}
/// XYZ Euler angles in radians.
pub(super) fn euler(angles: Vec3) -> Quat {
    Quat::from_euler(EulerRot::XYZ, angles.x, angles.y, angles.z)
}
/// A joint's transform in skeleton space, under positive uniform scale.
#[derive(Clone, Copy, Debug)]
pub(super) struct Joint {
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: f32,
}
impl Joint {
    pub const ORIGIN: Self = Self {
        position: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        scale: 1.,
    };
    pub fn child(self, local: &LocalPose) -> Result<Self> {
        let scale = local.scale;
        ensure!(
            scale.min_element() > 0.
                && scale.max_element() - scale.min_element() <= scale.max_element() * 1e-4,
            "pose filters require positive uniform scale on the joint and its ancestors"
        );
        Ok(Self {
            position: self.position + self.rotation * (local.translation * self.scale),
            rotation: (self.rotation * local.rotation).normalize(),
            scale: self.scale * scale.x,
        })
    }
    /// The local rotation that gives this child the skeleton-space `rotation`.
    pub fn local_rotation(self, rotation: Quat) -> Quat {
        (self.rotation.conjugate() * rotation).normalize()
    }
    /// The local translation that puts a child of this joint at `position`.
    pub fn local_position(self, position: Vec3) -> Vec3 {
        self.rotation.conjugate() * (position - self.position) / self.scale
    }
}
/// The bound hierarchy. Without a skeleton every binding is its own root.
#[derive(Clone, Copy)]
pub(super) struct Rig<'a>(pub Option<&'a Skeleton>);
impl Rig<'_> {
    pub fn parent(self, joint: usize) -> Option<usize> {
        self.0.and_then(|skeleton| skeleton.parents()[joint])
    }
    pub fn global(self, pose: &[LocalPose], joint: usize) -> Result<Joint> {
        let mut chain = vec![joint];
        while let Some(parent) = self.parent(chain[chain.len() - 1]) {
            chain.push(parent);
        }
        chain
            .iter()
            .rev()
            .try_fold(Joint::ORIGIN, |joint, &i| joint.child(&pose[i]))
    }
    /// The frame a joint's local transform is relative to.
    pub fn parent_of(self, pose: &[LocalPose], joint: usize) -> Result<Joint> {
        self.parent(joint)
            .map_or(Ok(Joint::ORIGIN), |parent| self.global(pose, parent))
    }
    /// Every joint index exists.
    pub fn check(joints: &[usize], count: usize) -> Result<()> {
        ensure!(
            joints.iter().all(|&joint| joint < count),
            "pose filter joint index outside the bound rig"
        );
        Ok(())
    }
    /// `chain` runs from parent to direct child.
    pub fn check_chain(self, chain: &[usize], count: usize) -> Result<()> {
        Self::check(chain, count)?;
        ensure!(
            chain
                .windows(2)
                .all(|pair| self.parent(pair[1]) == Some(pair[0])),
            "a joint chain must run from parent to direct child"
        );
        Ok(())
    }
}
/// Skeleton-space ray hit under a foot.
#[derive(Clone, Copy, Debug)]
pub struct GroundHit {
    /// The point hit.
    pub position: Vec3,
    /// Unit surface normal.
    pub normal: Vec3,
}
/// Traces from `origin` along `direction` (both in skeleton space) over `length` units.
pub type GroundProbe<'a> = dyn Fn(Vec3, Vec3, f32) -> Option<GroundHit> + 'a;
/// What a filter reads besides its input pose.
pub(super) struct FilterContext<'a> {
    pub rig: Rig<'a>,
    pub rest: &'a [LocalPose],
    pub parameters: &'a BTreeMap<String, Value>,
    pub dt: f32,
    /// Skeleton space to world space.
    pub world: Mat4,
    pub ground: Option<&'a GroundProbe<'a>>,
}
/// Per-player state of a filter node; restarting a state clears it.
#[derive(Clone, Default)]
pub(super) struct Memory {
    pub points: Vec<Vec3>,
    pub velocities: Vec<Vec3>,
    pub locks: [Option<(Vec3, Quat)>; 2],
}
impl Memory {
    pub fn world_points_mut(&mut self) -> impl Iterator<Item = &mut Vec3> {
        self.points
            .iter_mut()
            .chain(self.locks.iter_mut().flatten().map(|(point, _)| point))
    }
}
/// A node that changes one input pose.
pub(super) trait Filter: fmt::Debug + Send + Sync {
    /// Checks the authored joints against the bound rig.
    fn bind(&self, rig: Rig<'_>, rest: &[LocalPose]) -> Result<()>;
    /// Float variables that must stay in 0..1.
    fn weights(&self) -> Vec<&str>;
    fn requires_skeleton(&self) -> bool {
        false
    }
    fn uses_world_space(&self) -> bool {
        false
    }
    fn apply(
        &self,
        context: &FilterContext<'_>,
        pose: &mut [LocalPose],
        memory: &mut Memory,
    ) -> Result<()>;
}
