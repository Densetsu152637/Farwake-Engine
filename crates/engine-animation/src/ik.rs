//! Rotation-only two-bone and chain inverse kinematics in skeleton coordinates.
use crate::error::{Result, ensure};
use crate::{LocalPose, Quat, Skeleton, Vec3};
use glam::DVec3;

/// Bend angle between the two bone directions: zero is straight, PI is folded.
#[derive(Clone, Copy, Debug)]
pub struct BendLimits {
    min: f32,
    max: f32,
}
impl BendLimits {
    /// Limits the bend angle to `min..=max` radians.
    ///
    /// # Errors
    ///
    /// [`Error::Invalid`](crate::Error::Invalid) unless `0 <= min <= max <= PI`.
    pub fn new(min: f32, max: f32) -> Result<Self> {
        ensure!(
            min.is_finite()
                && max.is_finite()
                && 0. <= min
                && min <= max
                && max <= std::f32::consts::PI,
            "invalid IK bend limits"
        );
        Ok(Self { min, max })
    }
}
impl Default for BendLimits {
    fn default() -> Self {
        Self {
            min: 0.,
            max: std::f32::consts::PI,
        }
    }
}
/// A direct root -> middle -> end chain validated against a Skeleton.
#[derive(Clone, Debug)]
pub struct TwoBone {
    chain: [usize; 3],
    limits: BendLimits,
}
impl TwoBone {
    /// Validates the `[root, middle, end]` chain against the skeleton's rest pose.
    ///
    /// # Errors
    ///
    /// [`Error::Invalid`](crate::Error::Invalid) when an index is out of range or
    /// repeated, the joints are not a direct parent chain, the chain or an ancestor has
    /// non-uniform or nonpositive scale, or a bone has zero length;
    /// [`Error::Overflow`](crate::Error::Overflow) when a global matrix of the rest pose
    /// becomes non-finite.
    pub fn new(skeleton: &Skeleton, chain: [usize; 3], limits: BendLimits) -> Result<Self> {
        let solver = Self { chain, limits };
        solver.topology(skeleton)?;
        solver.geometry(skeleton, skeleton.rest_pose())?;
        Ok(solver)
    }
    fn topology(&self, skeleton: &Skeleton) -> Result<()> {
        let [root, mid, end] = self.chain;
        ensure!(
            self.chain.iter().all(|i| *i < skeleton.joint_count())
                && root != mid
                && mid != end
                && root != end,
            "invalid IK joint indices"
        );
        ensure!(
            skeleton.parents()[mid] == Some(root) && skeleton.parents()[end] == Some(mid),
            "IK requires a direct root -> middle -> end chain"
        );
        Ok(())
    }
    fn geometry(&self, skeleton: &Skeleton, pose: &[LocalPose]) -> Result<[DVec3; 3]> {
        self.topology(skeleton)?;
        ensure!(
            pose.len() == skeleton.joint_count(),
            "IK pose/skeleton mismatch"
        );
        // Uniform positive scale avoids shear and makes rotation-only length preservation exact.
        let mut current = Some(self.chain[2]);
        while let Some(i) = current {
            let scale = pose[i].scale;
            ensure!(
                scale.is_finite()
                    && scale.min_element() > 0.
                    && (scale.max_element() - scale.min_element()) <= scale.max_element() * 1e-5,
                "IK requires positive uniform scale on the chain and its ancestors"
            );
            current = skeleton.parents()[i];
        }
        let globals = skeleton.global_matrices(pose)?;
        let positions = self
            .chain
            .map(|i| globals[i].transform_point3(Vec3::ZERO).as_dvec3());
        let a = positions[1].distance(positions[0]);
        let b = positions[2].distance(positions[1]);
        ensure!(
            a.is_finite() && b.is_finite() && a > 1e-6 && b > 1e-6,
            "degenerate IK bone length"
        );
        Ok(positions)
    }
    /// Returns a new pose; errors never mutate the input. Target and pole are points in
    /// skeleton space. Unreachable targets clamp to the reachable interval and bend limits.
    /// A zero weight disables directional solving, while still validating the rig and pose.
    ///
    /// # Errors
    ///
    /// [`Error::Invalid`](crate::Error::Invalid) when the target, pole or weight is
    /// invalid, the chain or pose fails validation, the target coincides with the root,
    /// the pole is collinear with the target, the limits collapse the chain, or the solve
    /// loses bone length or misses its constrained pose;
    /// [`Error::Overflow`](crate::Error::Overflow) when a global matrix of the pose becomes
    /// non-finite.
    pub fn solve(
        &self,
        skeleton: &Skeleton,
        pose: &[LocalPose],
        target: Vec3,
        pole: Vec3,
        weight: f32,
    ) -> Result<Vec<LocalPose>> {
        ensure!(
            target.is_finite()
                && pole.is_finite()
                && weight.is_finite()
                && (0.0..=1.).contains(&weight),
            "invalid IK target, pole or weight"
        );
        let [r, m, e] = self.geometry(skeleton, pose)?;
        if weight == 0. {
            return Ok(pose.to_vec());
        }
        let target = target.as_dvec3();
        let pole = pole.as_dvec3();
        let direction = target - r;
        let distance = direction.length();
        ensure!(
            distance.is_finite() && distance > 1e-6,
            "IK target coincides with chain root"
        );
        let direction = direction / distance;
        let pole_direction = pole - r - direction * (pole - r).dot(direction);
        ensure!(
            pole_direction.length() > 1e-6,
            "IK pole is collinear with the target direction"
        );
        let pole_direction = pole_direction.normalize();
        let a = m.distance(r);
        let b = e.distance(m);
        let cosine = ((distance * distance - a * a - b * b) / (2. * a * b)).clamp(-1., 1.);
        let bend = cosine.acos().clamp(
            f64::from(self.limits.min).min(std::f64::consts::PI),
            f64::from(self.limits.max).min(std::f64::consts::PI),
        );
        let reach = (a * a + b * b + 2. * a * b * bend.cos()).max(0.).sqrt();
        ensure!(
            reach > 1e-6,
            "IK bend constraints collapse the end onto its root"
        );
        let along = (a * a - b * b + reach * reach) / (2. * reach);
        let height = (a * a - along * along).max(0.).sqrt();
        let desired_mid = r + direction * along + pole_direction * height;
        let desired_end = r + direction * reach;
        let mut solved = pose.to_vec();
        rotate_to(
            skeleton,
            &mut solved,
            self.chain[0],
            m - r,
            desired_mid - r,
            direction.cross(pole_direction),
        )?;
        let globals = skeleton.global_matrices(&solved)?;
        let mid = globals[self.chain[1]]
            .transform_point3(Vec3::ZERO)
            .as_dvec3();
        let end = globals[self.chain[2]]
            .transform_point3(Vec3::ZERO)
            .as_dvec3();
        rotate_to(
            skeleton,
            &mut solved,
            self.chain[1],
            end - mid,
            desired_end - mid,
            direction.cross(pole_direction),
        )?;
        for index in [self.chain[0], self.chain[1]] {
            solved[index].rotation = pose[index]
                .rotation
                .slerp(solved[index].rotation, weight)
                .normalize();
        }
        let result = self.geometry(skeleton, &solved)?;
        for (before, after) in [
            (a, result[1].distance(result[0])),
            (b, result[2].distance(result[1])),
        ] {
            ensure!(
                (before - after).abs() <= before * 2e-4 + 1e-6,
                "IK failed to preserve bone length"
            );
        }
        if weight == 1. {
            let tolerance = (a + b) * 2e-4 + 1e-6;
            ensure!(
                result[1].distance(desired_mid) <= tolerance
                    && result[2].distance(desired_end) <= tolerance,
                "IK failed to reach its constrained pose"
            );
        }
        Ok(solved)
    }
}
fn rotation(skeleton: &Skeleton, pose: &[LocalPose], joint: usize) -> Quat {
    let mut result = pose[joint].rotation;
    let mut current = skeleton.parents()[joint];
    while let Some(parent) = current {
        result = pose[parent].rotation * result;
        current = skeleton.parents()[parent];
    }
    result.normalize()
}
fn rotate_to(
    skeleton: &Skeleton,
    pose: &mut [LocalPose],
    joint: usize,
    from: DVec3,
    to: DVec3,
    plane_normal: DVec3,
) -> Result<()> {
    ensure!(
        from.length() > 1e-6 && to.length() > 1e-6,
        "degenerate IK rotation direction"
    );
    let from = from.normalize();
    let to = to.normalize();
    let cross = from.cross(to);
    let sine = cross.length();
    let cosine = from.dot(to).clamp(-1., 1.);
    let delta = if sine > 1e-8 {
        Quat::from_axis_angle((cross / sine).as_vec3(), sine.atan2(cosine) as f32)
    } else if cosine < 0. {
        // Antiparallel directions use the authored pole plane rather than an invented axis.
        let axis = plane_normal - from * plane_normal.dot(from);
        ensure!(axis.length() > 1e-8, "degenerate IK rotation plane");
        Quat::from_axis_angle(axis.normalize().as_vec3(), std::f32::consts::PI)
    } else {
        Quat::IDENTITY
    };
    let parent =
        skeleton.parents()[joint].map_or(Quat::IDENTITY, |parent| rotation(skeleton, pose, parent));
    pose[joint].rotation =
        (parent.conjugate() * delta * rotation(skeleton, pose, joint)).normalize();
    pose[joint].validate()
}

/// Most joints of one solved chain.
pub const MAX_CHAIN_JOINTS: usize = 32;
/// Most iterations of one chain solve.
pub const MAX_CHAIN_ITERATIONS: u32 = 64;

/// The iterative method of a chain solve.
#[derive(Clone, Copy, Debug, Default, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ChainSolver {
    /// Forward and backward reaching over joint positions.
    #[default]
    Fabrik,
    /// Cyclic coordinate descent over joint rotations.
    Ccd,
}
/// Method and bounds of a chain solve.
#[derive(Clone, Copy, Debug)]
pub struct ChainSettings {
    solver: ChainSolver,
    iterations: u32,
    tolerance: f32,
}
impl ChainSettings {
    /// Bounds a solve to `iterations` passes, stopping once the end is within `tolerance`.
    ///
    /// # Errors
    ///
    /// [`Error::Invalid`](crate::Error::Invalid) unless iterations are 1 to
    /// [`MAX_CHAIN_ITERATIONS`] and the tolerance is finite and positive.
    pub fn new(solver: ChainSolver, iterations: u32, tolerance: f32) -> Result<Self> {
        ensure!(
            (1..=MAX_CHAIN_ITERATIONS).contains(&iterations)
                && tolerance.is_finite()
                && tolerance > 0.,
            "invalid chain IK iterations or tolerance"
        );
        Ok(Self {
            solver,
            iterations,
            tolerance,
        })
    }
}
/// The result of a chain solve.
#[derive(Clone, Debug)]
pub struct ChainSolution {
    /// The solved pose; only the chain's rotations differ from the input.
    pub pose: Vec<LocalPose>,
    /// Passes used.
    pub iterations: u32,
    /// Distance left between the end joint and the target.
    pub distance: f32,
}
/// A chain's joints in skeleton space.
fn chain_points(
    base: (Vec3, Quat, f32),
    pose: &[LocalPose],
    chain: &[usize],
) -> Vec<(Vec3, Quat, f32)> {
    chain
        .iter()
        .scan(base, |(position, rotation, scale), &joint| {
            let local = pose[joint];
            *position += *rotation * (local.translation * *scale);
            *rotation = (*rotation * local.rotation).normalize();
            *scale *= local.scale.x;
            Some((*position, *rotation, *scale))
        })
        .collect()
}
/// Rotates chain joint `i` so that the direction to `from` becomes the direction to `to`.
fn turn(
    base: (Vec3, Quat, f32),
    pose: &mut [LocalPose],
    chain: &[usize],
    i: usize,
    from: Vec3,
    to: Vec3,
) {
    let points = chain_points(base, pose, chain);
    let origin = points[i].0;
    let (Some(from), Some(to)) = (
        (from - origin).try_normalize(),
        (to - origin).try_normalize(),
    ) else {
        return;
    };
    let parent = if i == 0 { base.1 } else { points[i - 1].1 };
    pose[chain[i]].rotation =
        (parent.conjugate() * Quat::from_rotation_arc(from, to) * points[i].1).normalize();
}
/// One forward and backward reaching pass over joint positions.
fn reach(points: &mut [Vec3], lengths: &[f32], target: Vec3) {
    let root = points[0];
    let end = points.len() - 1;
    points[end] = target;
    for i in (0..end).rev() {
        let back = (points[i] - points[i + 1])
            .try_normalize()
            .unwrap_or(Vec3::Y);
        points[i] = points[i + 1] + back * lengths[i];
    }
    points[0] = root;
    for i in 0..end {
        let on = (points[i + 1] - points[i])
            .try_normalize()
            .unwrap_or(Vec3::Y);
        points[i + 1] = points[i] + on * lengths[i];
    }
}
/// Bends `chain` (parent to direct child) so its last joint approaches `target`, a point in
/// skeleton space. A straight chain aimed along its own line cannot choose a bend and stays
/// straight.
///
/// # Errors
///
/// [`Error::Invalid`](crate::Error::Invalid) when the chain is shorter than two joints,
/// longer than [`MAX_CHAIN_JOINTS`], not a direct parent chain or has a zero-length bone,
/// the target is non-finite, or a scale is not positive and uniform.
pub fn solve_chain(
    skeleton: &Skeleton,
    pose: &[LocalPose],
    chain: &[usize],
    target: Vec3,
    settings: ChainSettings,
) -> Result<ChainSolution> {
    ensure!(
        (2..=MAX_CHAIN_JOINTS).contains(&chain.len())
            && chain.iter().all(|&i| i < skeleton.joint_count())
            && chain
                .windows(2)
                .all(|pair| skeleton.parents()[pair[1]] == Some(pair[0])),
        "chain IK requires a direct parent chain"
    );
    ensure!(
        target.is_finite() && pose.len() == skeleton.joint_count(),
        "invalid chain IK target or pose"
    );
    let mut current = Some(chain[chain.len() - 1]);
    while let Some(i) = current {
        let scale = pose[i].scale;
        ensure!(
            scale.min_element() > 0.
                && scale.max_element() - scale.min_element() <= scale.max_element() * 1e-4,
            "IK requires positive uniform scale on the chain and its ancestors"
        );
        current = skeleton.parents()[i];
    }
    let base = match skeleton.parents()[chain[0]] {
        Some(parent) => {
            let matrix = skeleton.global_matrices(pose)?[parent];
            let (scale, rotation, position) = matrix.to_scale_rotation_translation();
            (position, rotation.normalize(), scale.x)
        }
        None => (Vec3::ZERO, Quat::IDENTITY, 1.),
    };
    let mut solved = pose.to_vec();
    let start: Vec<Vec3> = chain_points(base, &solved, chain)
        .iter()
        .map(|p| p.0)
        .collect();
    let lengths: Vec<f32> = start.windows(2).map(|p| p[0].distance(p[1])).collect();
    ensure!(
        lengths.iter().all(|l| l.is_finite() && *l > 1e-6),
        "degenerate IK bone length"
    );
    let end = chain.len() - 1;
    let mut iterations = 0;
    let mut distance = start[end].distance(target);
    while distance > settings.tolerance && iterations < settings.iterations {
        iterations += 1;
        match settings.solver {
            ChainSolver::Ccd => {
                for i in (0..end).rev() {
                    let tip = chain_points(base, &solved, chain)[end].0;
                    turn(base, &mut solved, chain, i, tip, target);
                }
            }
            ChainSolver::Fabrik => {
                let mut points: Vec<Vec3> = chain_points(base, &solved, chain)
                    .iter()
                    .map(|p| p.0)
                    .collect();
                reach(&mut points, &lengths, target);
                for i in 0..end {
                    let child = chain_points(base, &solved, chain)[i + 1].0;
                    turn(base, &mut solved, chain, i, child, points[i + 1]);
                }
            }
        }
        distance = chain_points(base, &solved, chain)[end].0.distance(target);
    }
    Ok(ChainSolution {
        pose: solved,
        iterations,
        distance,
    })
}
