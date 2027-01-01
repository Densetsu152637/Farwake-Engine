use super::compile::{Node, valid_parameter};
use super::filter::{Filter, FilterContext, Rig};
use super::machine::{self, State, StateEvent};
use super::{Graph, GraphRigs, GroundProbe, PoseContext, PoseNode};
use crate::error::{Error, Result, ensure};
use crate::{
    Clip, ClipEvent, LocalPose, Mat4, Skeleton, Vec3, blend_poses, ik::TwoBone,
    retarget::RetargetMap,
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

/// One event from a contributing clip. Shared clip nodes emit once per update.
#[derive(Clone, Debug, PartialEq)]
pub struct GraphEvent {
    /// Asset ID of the clip that emitted the event.
    pub clip: String,
    /// The clip event.
    pub event: ClipEvent,
}
/// Stateful evaluator. Graph topology and assets stay immutable; parameters are checked atomically.
pub struct GraphPlayer {
    graph: Arc<Graph>,
    rest: Vec<LocalPose>,
    skeleton: Option<Arc<Skeleton>>,
    solvers: Vec<Option<TwoBone>>,
    retargeters: Vec<Option<RetargetMap>>,
    clips: BTreeMap<String, Arc<Clip>>,
    parameters: BTreeMap<String, Value>,
    states: Vec<State>,
    pose: Vec<LocalPose>,
    state_events: Vec<StateEvent>,
    consumed: BTreeSet<String>,
}
impl GraphPlayer {
    /// Binds a graph without IK or retarget nodes, using authored parameter defaults.
    ///
    /// # Errors
    ///
    /// [`Error::Invalid`] when the rest pose is empty, over 4096 joints, over the pose
    /// budget or invalid, a clip's joint count differs from its rig, a retarget or IK
    /// binding fails, an override is unknown or mistyped, the graph needs a skeleton, or
    /// the first evaluation fails; [`Error::Missing`] when a clip or rig the graph names
    /// is absent; [`Error::Overflow`] when binding a retarget or IK chain, or the first
    /// evaluation, produces a non-finite matrix or pose.
    pub fn new(
        graph: Arc<Graph>,
        rest: Vec<LocalPose>,
        clips: BTreeMap<String, Arc<Clip>>,
    ) -> Result<Self> {
        Self::with_parameters(graph, rest, clips, &BTreeMap::new())
    }
    /// Applies and validates initial overrides before the first pose evaluation. The
    /// graph must not need a skeleton.
    ///
    /// # Errors
    ///
    /// The errors of [`GraphPlayer::new`].
    pub fn with_parameters(
        graph: Arc<Graph>,
        rest: Vec<LocalPose>,
        clips: BTreeMap<String, Arc<Clip>>,
        parameters: &BTreeMap<String, Value>,
    ) -> Result<Self> {
        ensure!(
            !graph.requires_skeleton(),
            "Graph requires an explicit Skeleton"
        );
        Self::bound(graph, rest, clips, None, parameters, None)
    }
    /// Binds the complete validated hierarchy and its local rest pose for IK nodes.
    ///
    /// # Errors
    ///
    /// The errors of [`GraphPlayer::new`].
    pub fn with_skeleton(
        graph: Arc<Graph>,
        skeleton: Arc<Skeleton>,
        clips: BTreeMap<String, Arc<Clip>>,
        parameters: &BTreeMap<String, Value>,
    ) -> Result<Self> {
        Self::bound(
            graph,
            skeleton.rest_pose().to_vec(),
            clips,
            Some(skeleton),
            parameters,
            None,
        )
    }
    /// Binds explicit target/source rig IDs without changing the established IK constructor.
    ///
    /// # Errors
    ///
    /// The errors of [`GraphPlayer::new`].
    pub fn with_rigs(
        graph: Arc<Graph>,
        rigs: GraphRigs,
        clips: BTreeMap<String, Arc<Clip>>,
        parameters: &BTreeMap<String, Value>,
    ) -> Result<Self> {
        let target = rigs.target.clone();
        Self::bound(
            graph,
            target.rest_pose().to_vec(),
            clips,
            Some(target),
            parameters,
            Some(rigs),
        )
    }
    fn bound(
        graph: Arc<Graph>,
        rest: Vec<LocalPose>,
        clips: BTreeMap<String, Arc<Clip>>,
        skeleton: Option<Arc<Skeleton>>,
        parameters: &BTreeMap<String, Value>,
        rigs: Option<GraphRigs>,
    ) -> Result<Self> {
        ensure!(
            !rest.is_empty() && rest.len() <= 4096 && graph.nodes.len() * rest.len() <= 262144,
            "animation graph pose budget exceeded"
        );
        for pose in &rest {
            pose.validate()?;
        }
        for id in graph.clip_ids() {
            ensure!(
                clips.contains_key(id),
                Missing,
                "missing animation clip {id}"
            );
        }
        for node in &graph.nodes {
            if let Node::Clip { id, .. } = node {
                ensure!(
                    clips[id].joint_count() == rest.len(),
                    "target clip joint count differs: {id}"
                );
            }
        }
        let retargeters = if let Some(rigs) = rigs {
            graph.bind_retargets(&rigs, &clips)?
        } else {
            ensure!(
                graph.retargets().next().is_none(),
                "Retarget graph requires named rig bindings"
            );
            vec![None; graph.nodes.len()]
        };
        let solvers = graph
            .nodes
            .iter()
            .map(|node| match node {
                Node::Ik { chain, limits, .. } => Ok(Some(TwoBone::new(
                    skeleton
                        .as_deref()
                        .ok_or_else(|| Error::Missing("IK requires a Skeleton".to_owned()))?,
                    *chain,
                    *limits,
                )?)),
                _ => Ok(None),
            })
            .collect::<Result<Vec<_>>>()?;
        let states = initial_states(&graph, Rig(skeleton.as_deref()), &rest)?;
        let mut player = Self {
            parameters: graph.parameters.clone(),
            pose: rest.clone(),
            graph,
            rest,
            skeleton,
            solvers,
            retargeters,
            clips,
            states,
            state_events: Vec::new(),
            consumed: BTreeSet::new(),
        };
        player.set_parameters(parameters)?;
        player.evaluate(0., false, Mat4::IDENTITY, None)?;
        Ok(player)
    }
    /// Re-express planted feet and chain points after the world origin moves by
    /// `delta` (new origin minus old). Local poses, rotations and velocities stay unchanged.
    ///
    /// # Errors
    /// Returns [`Error::Invalid`] without modifying the player if the shift or any
    /// resulting point is non-finite.
    pub fn shift_world_origin(&mut self, delta: [f64; 3]) -> Result<()> {
        let shift = |point: Vec3| {
            Vec3::from_array(std::array::from_fn(|i| {
                (f64::from(point[i]) - delta[i]) as f32
            }))
        };
        ensure!(
            delta.iter().all(|x| x.is_finite())
                && self
                    .states
                    .iter_mut()
                    .flat_map(|s| s.memory.world_points_mut())
                    .all(|p| shift(*p).is_finite()),
            "invalid animation origin shift"
        );
        for point in self
            .states
            .iter_mut()
            .flat_map(|s| s.memory.world_points_mut())
        {
            *point = shift(*point);
        }
        Ok(())
    }

    /// Local poses supplied when the player was bound, before sampling any clip.
    #[must_use]
    pub fn rest_pose(&self) -> &[LocalPose] {
        &self.rest
    }
    /// The output pose of the last evaluation.
    #[must_use]
    pub fn pose(&self) -> &[LocalPose] {
        &self.pose
    }
    /// State events of the last update, from machines with `state_events` enabled.
    #[must_use]
    pub fn state_events(&self) -> &[StateEvent] {
        &self.state_events
    }
    /// Trigger variables the last update consumed. The player has reset them to false; a
    /// host that replaces the overrides must drop them too, or they fire again.
    #[must_use]
    pub fn consumed_triggers(&self) -> &BTreeSet<String> {
        &self.consumed
    }
    /// Current parameter values, defaults included.
    #[must_use]
    pub fn parameters(&self) -> &BTreeMap<String, Value> {
        &self.parameters
    }
    /// Replaces overrides, resetting omitted variables to their authored defaults.
    ///
    /// # Errors
    ///
    /// [`Error::Invalid`] when an override names an unknown variable, has the wrong type,
    /// or leaves an IK weight outside `0..=1`; the parameters are then unchanged.
    pub fn set_parameters(&mut self, overrides: &BTreeMap<String, Value>) -> Result<()> {
        let mut values = self.graph.parameters.clone();
        for (name, value) in overrides {
            ensure!(
                self.graph
                    .parameters
                    .get(name)
                    .is_some_and(|default| valid_parameter(default, value)),
                "unknown or mistyped animation parameter {name}"
            );
            values.insert(name.clone(), value.clone());
        }
        for node in &self.graph.nodes {
            let weights = match node {
                Node::Ik { weight, .. } => vec![weight.as_str()],
                Node::Filter { filter, .. } => filter.weights(),
                _ => Vec::new(),
            };
            for weight in weights {
                ensure!(
                    values[weight]
                        .as_f64()
                        .is_some_and(|v| (0.0..=1.).contains(&v)),
                    "animation weight {weight} must be in 0..1"
                );
            }
        }
        self.parameters = values;
        Ok(())
    }
    /// Transactional pose/time update; invalid output or event overflow retains the previous state.
    ///
    /// # Errors
    ///
    /// [`Error::Invalid`] when `dt` is outside `0..=60` or a node's evaluation fails,
    /// [`Error::Overflow`] when a clip clock or pose overflows, and [`Error::Capacity`]
    /// past 4096 events.
    pub fn update(&mut self, dt: f32) -> Result<Vec<GraphEvent>> {
        self.update_in_world(dt, Mat4::IDENTITY, None)
    }
    /// [`update`](Self::update) for a rig that stands in a world: `world` takes skeleton space
    /// to world space, so locked feet and spring chains react to the owner's motion, and
    /// `ground` answers the foot traces of grounding nodes in skeleton space.
    ///
    /// # Errors
    ///
    /// The errors of [`update`](Self::update), and [`Error::Invalid`] when `world` is
    /// non-finite or singular.
    pub fn update_in_world(
        &mut self,
        dt: f32,
        world: Mat4,
        ground: Option<&GroundProbe<'_>>,
    ) -> Result<Vec<GraphEvent>> {
        ensure!(
            dt.is_finite() && (0.0..=60.).contains(&dt),
            "invalid animation timestep"
        );
        ensure!(
            world.is_finite() && world.determinant().abs() > 1e-12,
            "invalid animation world transform"
        );
        self.evaluate(dt, true, world, ground)
    }
    fn evaluate(
        &mut self,
        dt: f32,
        transition: bool,
        world: Mat4,
        ground: Option<&GroundProbe<'_>>,
    ) -> Result<Vec<GraphEvent>> {
        let mut states = self.states.clone();
        let step = transition.then(|| {
            machine::step(
                &self.graph.nodes,
                &self.graph.order,
                &mut states,
                &self.parameters,
                dt,
            )
        });
        let needed = machine::needed(&self.graph.nodes, self.graph.output, &states);
        let mut poses: Vec<Vec<LocalPose>> = vec![Vec::new(); self.graph.nodes.len()];
        let mut contributing: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); self.graph.nodes.len()];
        // Each clip node's clock interval of this update.
        let mut played = vec![(0., 0.); self.graph.nodes.len()];
        for &i in &self.graph.order {
            let held = step.as_ref().is_some_and(|step| step.held[i]);
            let dt = if held { 0. } else { dt };
            let playback = self.graph.nodes[i].playback();
            if let Some((id, speed, looping)) = playback {
                played[i] = (states[i].time, states[i].time + dt * speed);
                states[i].finished = !looping && played[i].1 >= self.clips[id].duration();
                contributing[i].insert(i);
                if !needed[i] {
                    advance(&self.clips[id], &mut states[i], played[i].1, looping)?;
                }
            }
            if !needed[i] {
                continue;
            }
            let mut inputs = Vec::new();
            let frame = Frame {
                poses: &poses,
                dt,
                world,
                ground,
            };
            let pose = self.node_pose(i, &mut states[i], &frame, &mut inputs)?;
            for (input, weight) in inputs {
                if weight > 0. {
                    let sources = contributing[input].clone();
                    contributing[i].extend(sources);
                }
            }
            if playback.is_none() {
                states[i].finished = !contributing[i].is_empty()
                    && contributing[i].iter().all(|&j| states[j].finished);
            }
            if matches!(self.graph.nodes[i], Node::Machine { .. }) {
                states[i].displayed = pose.clone();
            }
            poses[i] = pose;
        }
        let events = self.events(&contributing[self.graph.output], &played)?;
        self.states = states;
        self.pose = std::mem::take(&mut poses[self.graph.output]);
        if let Some(step) = step {
            for name in &step.consumed {
                self.parameters.insert(name.clone(), Value::Bool(false));
            }
            self.consumed = step.consumed;
            self.state_events = step.events;
        }
        Ok(events)
    }
    /// Events of the clips that contribute to the output over this update.
    fn events(
        &self,
        contributing: &BTreeSet<usize>,
        played: &[(f32, f32)],
    ) -> Result<Vec<GraphEvent>> {
        let mut events = Vec::new();
        for &i in contributing {
            if let Some((id, _, looping)) = self.graph.nodes[i].playback() {
                for event in self.clips[id].events_between(played[i].0, played[i].1, looping)? {
                    ensure!(
                        events.len() < 4096,
                        Capacity,
                        "animation graph event capacity exceeded"
                    );
                    events.push(GraphEvent {
                        clip: id.to_owned(),
                        event,
                    });
                }
            }
        }
        Ok(events)
    }
    /// A compiled float parameter as `f32`.
    fn number(&self, name: &str) -> Result<f32> {
        let value = self.parameters[name].as_f64();
        value
            .map(|v| v as f32)
            .ok_or_else(|| Error::Invalid(format!("animation parameter {name} is not a number")))
    }
    /// A compiled vec3 parameter.
    fn vector(&self, name: &str) -> Result<Vec3> {
        let mut out = [0.; 3];
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = self.parameters[name][i].as_f64().ok_or_else(|| {
                Error::Invalid(format!("animation parameter {name} is not a vec3"))
            })? as f32;
        }
        Ok(Vec3::from_array(out))
    }
    /// Evaluates node `i`, pushing each input it reads and that input's weight.
    fn node_pose(
        &self,
        i: usize,
        state: &mut State,
        frame: &Frame<'_>,
        inputs: &mut Vec<(usize, f32)>,
    ) -> Result<Vec<LocalPose>> {
        let poses = frame.poses;
        Ok(match &self.graph.nodes[i] {
            Node::Output(input) => {
                inputs.push((*input, 1.));
                poses[*input].clone()
            }
            Node::Clip { id, speed, looping } => sample(
                &self.clips[id],
                state,
                frame.dt,
                *speed,
                *looping,
                &self.rest,
            )?,
            Node::RetargetClip(spec) => {
                let map = self.retargeters[i]
                    .as_ref()
                    .ok_or_else(|| Error::Missing("retarget binding".to_owned()))?;
                let source = sample(
                    &self.clips[&spec.clip],
                    state,
                    frame.dt,
                    spec.speed,
                    spec.looping,
                    map.source().rest_pose(),
                )?;
                map.apply(&source)?
            }
            Node::Blend { a, b, parameter } => {
                let weight = self.number(parameter)?.clamp(0., 1.);
                inputs.extend([(*a, 1. - weight), (*b, weight)]);
                blend_poses(&poses[*a], &poses[*b], weight)?
            }
            Node::One {
                inputs: samples,
                parameter,
                space,
            } => {
                let weights = space.weights(self.number(parameter)?)?;
                inputs.extend(samples.iter().copied().zip(weights));
                weighted_pose(poses, inputs)?
            }
            Node::Two {
                inputs: samples,
                x,
                y,
                space,
            } => {
                let weights = space.weights([self.number(x)?, self.number(y)?])?;
                inputs.extend(samples.iter().copied().zip(weights));
                weighted_pose(poses, inputs)?
            }
            Node::Ik {
                input,
                target,
                pole,
                weight,
                ..
            } => {
                inputs.push((*input, 1.));
                self.two_bone(i, &poses[*input], [target, pole, weight])?
            }
            Node::Machine {
                inputs: samples, ..
            } => {
                let target = samples[state.active];
                inputs.push((target, 1.));
                machine::fade(state, &poses[target], frame.dt)?
            }
            Node::Filter { input, filter } => {
                inputs.push((*input, 1.));
                self.filtered(filter.as_ref(), &poses[*input], state, frame)?
            }
            Node::Custom {
                inputs: sources,
                node,
            } => {
                inputs.extend(sources.iter().map(|&input| (input, 1.)));
                self.custom(node.as_ref(), sources, frame)?
            }
        })
    }
    fn two_bone(
        &self,
        i: usize,
        input: &[LocalPose],
        [target, pole, weight]: [&String; 3],
    ) -> Result<Vec<LocalPose>> {
        let solver = self.solvers[i]
            .as_ref()
            .ok_or_else(|| Error::Missing("bound IK solver".to_owned()))?;
        let skeleton = self
            .skeleton
            .as_deref()
            .ok_or_else(|| Error::Missing("IK requires a Skeleton".to_owned()))?;
        solver.solve(
            skeleton,
            input,
            self.vector(target)?,
            self.vector(pole)?,
            self.number(weight)?,
        )
    }
    fn filtered(
        &self,
        filter: &dyn Filter,
        input: &[LocalPose],
        state: &mut State,
        frame: &Frame<'_>,
    ) -> Result<Vec<LocalPose>> {
        let mut pose = input.to_vec();
        let context = FilterContext {
            rig: Rig(self.skeleton.as_deref()),
            rest: &self.rest,
            parameters: &self.parameters,
            dt: frame.dt,
            world: frame.world,
            ground: frame.ground,
        };
        filter.apply(&context, &mut pose, &mut state.memory)?;
        for joint in &pose {
            joint.validate()?;
        }
        Ok(pose)
    }
    fn custom(
        &self,
        node: &dyn PoseNode,
        sources: &[usize],
        frame: &Frame<'_>,
    ) -> Result<Vec<LocalPose>> {
        let sources: Vec<&[LocalPose]> = sources
            .iter()
            .map(|&input| frame.poses[input].as_slice())
            .collect();
        let pose = node.evaluate(&PoseContext {
            inputs: &sources,
            rest: &self.rest,
            skeleton: self.skeleton.as_deref(),
            parameters: &self.parameters,
            dt: frame.dt,
        })?;
        ensure!(
            pose.len() == self.rest.len(),
            "custom pose node returned the wrong joint count"
        );
        for joint in &pose {
            joint.validate()?;
        }
        Ok(pose)
    }
}
/// Binds every filter to the rig and starts each machine in its initial state.
fn initial_states(graph: &Graph, rig: Rig<'_>, rest: &[LocalPose]) -> Result<Vec<State>> {
    graph
        .nodes
        .iter()
        .map(|node| {
            let mut state = State::default();
            match node {
                Node::Machine { initial, .. } => state.active = *initial,
                Node::Filter { filter, .. } => filter.bind(rig, rest)?,
                _ => {}
            }
            Ok(state)
        })
        .collect()
}
/// The poses evaluated so far in one update, with its time step.
struct Frame<'a> {
    poses: &'a [Vec<LocalPose>],
    dt: f32,
    world: Mat4,
    ground: Option<&'a GroundProbe<'a>>,
}
fn weighted_pose(poses: &[Vec<LocalPose>], inputs: &[(usize, f32)]) -> Result<Vec<LocalPose>> {
    let mut total = 0.;
    let mut result: Option<Vec<LocalPose>> = None;
    for &(input, weight) in inputs {
        if weight > 0. {
            total += weight;
            result = Some(if let Some(current) = result {
                blend_poses(&current, &poses[input], weight / total)?
            } else {
                poses[input].clone()
            });
        }
    }
    result.ok_or_else(|| Error::Invalid("blend has no positive sample weight".to_owned()))
}

fn sample(
    clip: &Clip,
    state: &mut State,
    dt: f32,
    speed: f32,
    looping: bool,
    rest: &[LocalPose],
) -> Result<Vec<LocalPose>> {
    let next = state.time + dt * speed;
    ensure!(next.is_finite(), Overflow, "animation clip clock overflow");
    let pose = clip.sample(next, looping, rest)?;
    advance(clip, state, next, looping)?;
    Ok(pose)
}
fn advance(clip: &Clip, state: &mut State, next: f32, looping: bool) -> Result<()> {
    ensure!(next.is_finite(), Overflow, "animation clip clock overflow");
    state.time = if looping {
        next.rem_euclid(clip.duration())
    } else {
        next.min(clip.duration())
    };
    Ok(())
}
