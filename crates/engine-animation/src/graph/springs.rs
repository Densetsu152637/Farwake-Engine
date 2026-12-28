//! Spring and trail follow-through of a joint chain, simulated in world space.
use super::filter::{
    Authored, Filter, FilterContext, Memory, Problem, Rig, Weight, finite, invalid,
};
use crate::error::{Result, ensure};
use crate::{LocalPose, Quat, Vec3};
use serde::Deserialize;
use std::{collections::BTreeSet, sync::Arc};

/// Most joints of one spring or trail chain.
pub const MAX_SPRING_JOINTS: usize = 32;
/// Most colliders of one spring chain.
pub const MAX_SPRING_COLLIDERS: usize = 16;

/// Longest simulated time of one update; a longer step is cut to it.
const MAX_FRAME: f32 = 0.1;
const MAX_SUBSTEP: f32 = 1. / 120.;
/// Most passes over the colliders and the angle limit for one joint in one substep.
const MAX_COLLIDER_PASSES: u32 = 16;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ColliderDocument {
    joint: Option<usize>,
    center: [f32; 3],
    end: Option<[f32; 3]>,
    radius: f32,
}
/// A sphere, or a capsule when it has an `end`, in a joint's frame or in skeleton space.
#[derive(Debug)]
struct Collider {
    joint: Option<usize>,
    center: Vec3,
    end: Vec3,
    radius: f32,
}
#[derive(Debug)]
enum Motion {
    Spring {
        stiffness: f32,
        /// Fraction of the velocity lost per sixtieth of a second.
        damping: f32,
        gravity: Vec3,
        limit: f32,
        radius: f32,
        colliders: Vec<Collider>,
    },
    Trail {
        /// Seconds in which a joint covers about two thirds of the way to its place.
        delay: f32,
    },
}
#[derive(Debug)]
pub(super) struct FollowChain {
    joints: Vec<usize>,
    motion: Motion,
    weight: Weight,
}
fn within(value: f32, max: f32, name: &str) -> Result<f32, Problem> {
    if value.is_finite() && (0.0..=max).contains(&value) {
        Ok(value)
    } else {
        Err(invalid(format!("{name} must be in 0..{max}")))
    }
}
fn chain(authored: &Authored<'_>) -> Result<Vec<usize>, Problem> {
    let joints: Vec<usize> = authored.parsed("joints")?;
    if joints.len() > MAX_SPRING_JOINTS {
        return Err(Problem::Limit("too many joints in one chain".into()));
    }
    if joints.len() < 2 || joints.iter().collect::<BTreeSet<_>>().len() != joints.len() {
        return Err(invalid("a follow chain needs two or more distinct joints"));
    }
    Ok(joints)
}
fn colliders(authored: &Authored<'_>) -> Result<Vec<Collider>, Problem> {
    let documents: Vec<ColliderDocument> = authored.parsed("colliders")?;
    if documents.len() > MAX_SPRING_COLLIDERS {
        return Err(Problem::Limit("too many colliders".into()));
    }
    documents
        .into_iter()
        .map(|d| {
            let center = finite(d.center)?;
            Ok(Collider {
                joint: d.joint,
                center,
                end: d.end.map(finite).transpose()?.unwrap_or(center),
                radius: within(d.radius, 1000., "collider radius")?,
            })
        })
        .collect()
}
impl FollowChain {
    pub(super) fn spring(authored: &Authored<'_>) -> Result<Arc<dyn Filter>, Problem> {
        let gravity = finite(authored.parsed("gravity")?)?;
        if gravity.length() > 1000. {
            return Err(invalid(
                "gravity must be at most 1000 units per second squared",
            ));
        }
        Ok(Arc::new(Self {
            joints: chain(authored)?,
            motion: Motion::Spring {
                stiffness: within(authored.parsed("stiffness")?, 1000., "stiffness")?,
                damping: within(authored.parsed("damping")?, 1., "damping")?,
                gravity,
                limit: within(
                    authored.parsed("angle_limit")?,
                    std::f32::consts::PI,
                    "angle_limit",
                )?,
                radius: within(authored.parsed("radius")?, 100., "radius")?,
                colliders: colliders(authored)?,
            },
            weight: authored.weight(authored.params.get("weight"))?,
        }))
    }
    pub(super) fn trail(authored: &Authored<'_>) -> Result<Arc<dyn Filter>, Problem> {
        Ok(Arc::new(Self {
            joints: chain(authored)?,
            motion: Motion::Trail {
                delay: within(authored.parsed("delay")?, 10., "delay")?,
            },
            weight: authored.weight(authored.params.get("weight"))?,
        }))
    }
}
/// The direction at `limit` radians from `axis`, toward `direction`, when it lies outside.
fn limited(direction: Vec3, axis: Vec3, limit: f32) -> Vec3 {
    let angle = axis.angle_between(direction);
    if angle <= limit {
        return direction;
    }
    let normal = axis
        .cross(direction)
        .try_normalize()
        .unwrap_or_else(|| axis.any_orthonormal_vector());
    Quat::from_axis_angle(normal, limit) * axis
}
/// Swings a point `length` from `parent` out of a sphere without changing that distance.
fn swing_out(parent: Vec3, point: Vec3, length: f32, center: Vec3, radius: f32) -> Vec3 {
    let to_center = center - parent;
    let distance = to_center.length();
    if point.distance(center) >= radius || distance <= 1e-6 {
        return point;
    }
    let toward = to_center / distance;
    let direction = (point - parent).normalize_or_zero();
    let cosine =
        (length * length + distance * distance - radius * radius) / (2. * length * distance);
    let angle = cosine.clamp(-1., 1.).acos();
    let normal = toward
        .cross(direction)
        .try_normalize()
        .unwrap_or_else(|| toward.any_orthonormal_vector());
    parent + Quat::from_axis_angle(normal, angle) * toward * length
}
/// The closest point to `point` on the segment from `a` to `b`.
fn closest(a: Vec3, b: Vec3, point: Vec3) -> Vec3 {
    let along = b - a;
    let length = along.length_squared();
    if length <= 1e-12 {
        return a;
    }
    a + along * ((point - a).dot(along) / length).clamp(0., 1.)
}
/// One chain as the animation poses it, in world space.
struct Animated {
    points: Vec<Vec3>,
    lengths: Vec<f32>,
    /// Collider segments and radii in world space.
    colliders: Vec<(Vec3, Vec3, f32)>,
}
impl FollowChain {
    fn animated(&self, context: &FilterContext<'_>, pose: &[LocalPose]) -> Result<Animated> {
        let points = self
            .joints
            .iter()
            .map(|&joint| {
                let joint = context.rig.global(pose, joint)?;
                Ok(context.world.transform_point3(joint.position))
            })
            .collect::<Result<Vec<_>>>()?;
        let lengths = points.windows(2).map(|p| p[0].distance(p[1])).collect();
        let scale = context.world.transform_vector3(Vec3::X).length();
        let mut colliders = Vec::new();
        if let Motion::Spring {
            colliders: authored,
            ..
        } = &self.motion
        {
            for collider in authored {
                let (mut a, mut b, mut radius) = (collider.center, collider.end, collider.radius);
                if let Some(joint) = collider.joint {
                    let joint = context.rig.global(pose, joint)?;
                    a = joint.position + joint.rotation * (a * joint.scale);
                    b = joint.position + joint.rotation * (b * joint.scale);
                    radius *= joint.scale;
                }
                colliders.push((
                    context.world.transform_point3(a),
                    context.world.transform_point3(b),
                    radius * scale,
                ));
            }
        }
        Ok(Animated {
            points,
            lengths,
            colliders,
        })
    }
    fn simulate(&self, animated: &Animated, memory: &mut Memory, dt: f32) {
        let frame = dt.min(MAX_FRAME);
        let steps = (frame / MAX_SUBSTEP).ceil().max(1.);
        let h = frame / steps;
        let count = self.joints.len();
        let root_from = memory.points[0];
        for step in 1..=steps as u32 {
            // The root travels evenly over the update, so the result does not jump with it.
            memory.points[0] = root_from.lerp(animated.points[0], step as f32 / steps);
            for i in 1..count {
                let parent = memory.points[i - 1];
                let rest = animated.points[i] - animated.points[i - 1];
                let length = animated.lengths[i - 1];
                let current = memory.points[i];
                let Some(axis) = rest.try_normalize() else {
                    memory.points[i] = parent;
                    continue;
                };
                let next = match &self.motion {
                    Motion::Spring {
                        stiffness,
                        damping,
                        gravity,
                        ..
                    } => {
                        let kept = (1. - damping).powf(h * 60.);
                        let velocity = (current - memory.previous[i]) / h * kept
                            + ((parent + rest - current) * *stiffness + *gravity) * h;
                        current + velocity * h
                    }
                    Motion::Trail { delay } => {
                        let share = if *delay > 0. {
                            1. - (-h / delay).exp()
                        } else {
                            1.
                        };
                        current.lerp(parent + rest, share)
                    }
                };
                let mut direction = (next - parent).try_normalize().unwrap_or(axis);
                memory.previous[i] = current;
                if let Motion::Spring { limit, radius, .. } = &self.motion {
                    direction = limited(direction, axis, *limit);
                    let mut point = parent + direction * length;
                    // Leaving one collider can move the joint into another or past the
                    // angle limit, so repeat until nothing moves it. The colliders are
                    // applied last and win when both cannot hold.
                    for _ in 0..MAX_COLLIDER_PASSES {
                        let toward = (point - parent).try_normalize().unwrap_or(axis);
                        let clamped = parent + limited(toward, axis, *limit) * length;
                        point = clamped;
                        for &(a, b, size) in &animated.colliders {
                            // A capsule's closest point moves as the joint swings.
                            for _ in 0..8 {
                                let center = closest(a, b, point);
                                point = swing_out(parent, point, length, center, size + radius);
                            }
                        }
                        if point.distance(clamped) <= 1e-5 {
                            break;
                        }
                    }
                    memory.points[i] = point;
                } else {
                    memory.points[i] = parent + direction * length;
                }
            }
        }
    }
}
impl Filter for FollowChain {
    fn bind(&self, rig: Rig<'_>, rest: &[LocalPose]) -> Result<()> {
        rig.check_chain(&self.joints, rest.len())?;
        if let Motion::Spring { colliders, .. } = &self.motion {
            let joints: Vec<usize> = colliders.iter().filter_map(|c| c.joint).collect();
            Rig::check(&joints, rest.len())?;
        }
        ensure!(rig.0.is_some(), "a follow chain requires a Skeleton");
        Ok(())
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
        memory: &mut Memory,
    ) -> Result<()> {
        let weight = self.weight.get(context.parameters);
        if weight <= 0. {
            *memory = Memory::default();
            return Ok(());
        }
        // Binding evaluations take no time and may not know the world yet.
        if context.dt <= 0. && memory.points.is_empty() {
            return Ok(());
        }
        let animated = self.animated(context, pose)?;
        let reach: f32 = animated.lengths.iter().sum();
        // A root that moved further than twice the chain teleported: start again at rest.
        let restart = memory.points.len() != self.joints.len()
            || memory.points[0].distance(animated.points[0]) > 2. * reach;
        if restart {
            memory.points.clone_from(&animated.points);
            memory.previous.clone_from(&animated.points);
        } else if context.dt > 0. {
            self.simulate(&animated, memory, context.dt);
        }
        let inverse = context.world.inverse();
        for i in 0..self.joints.len() - 1 {
            let joint = self.joints[i];
            let parent = context.rig.parent_of(pose, joint)?;
            let current = parent.child(&pose[joint])?;
            let child = current.child(&pose[self.joints[i + 1]])?.position;
            let wanted = inverse.transform_vector3(memory.points[i + 1] - memory.points[i]);
            let (Some(from), Some(to)) = (
                (child - current.position).try_normalize(),
                wanted.try_normalize(),
            ) else {
                continue;
            };
            let turned = Quat::from_rotation_arc(from, to) * current.rotation;
            let blended = current
                .rotation
                .slerp(turned.normalize(), weight)
                .normalize();
            pose[joint].rotation = parent.local_rotation(blended);
        }
        Ok(())
    }
}
