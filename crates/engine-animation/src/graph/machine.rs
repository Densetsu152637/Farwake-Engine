//! State machine stepping: transition choice, fades, inertialization and state events.
use super::compile::Node;
use super::filter::Memory;
use super::transition::{Curve, Mode, Transition};
use crate::error::Result;
use crate::{LocalPose, Quat, blend_poses};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// What a state event reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatePhase {
    /// The machine entered the state.
    Enter,
    /// The state is the active one in this update.
    Update,
    /// The machine left the state.
    Exit,
}
/// One event of a state machine that has `state_events` enabled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateEvent {
    /// Node ID of the state machine.
    pub machine: String,
    /// Name of the state.
    pub state: String,
    /// Enter, update or exit.
    pub phase: StatePhase,
}
#[derive(Clone)]
pub(super) enum FadeKind {
    Crossfade,
    /// `offset` is taken from the first evaluation after the switch.
    Inertial {
        outgoing: usize,
        offset: Option<Vec<LocalPose>>,
    },
}
#[derive(Clone)]
pub(super) struct Fade {
    from: Vec<LocalPose>,
    elapsed: f32,
    duration: f32,
    curve: Curve,
    kind: FadeKind,
}
#[derive(Clone, Default)]
pub(super) struct State {
    pub time: f32,
    pub active: usize,
    /// Seconds in the active state.
    pub elapsed: f32,
    /// Whether the node's clips had all reached their end at the last evaluation.
    pub finished: bool,
    pub entered: bool,
    pub fade: Option<Fade>,
    pub displayed: Vec<LocalPose>,
    pub memory: Memory,
}
/// Outcome of the transition pass of one update.
pub(super) struct Step {
    /// Nodes restarted by this update; their clocks do not advance in it.
    pub held: Vec<bool>,
    pub events: Vec<StateEvent>,
    pub consumed: BTreeSet<String>,
}
/// Takes at most one transition per machine, consumers before their inputs so that a
/// restarted inner machine decides from its restarted state.
pub(super) fn step(
    nodes: &[Node],
    order: &[usize],
    states: &mut [State],
    parameters: &BTreeMap<String, Value>,
    dt: f32,
) -> Step {
    let mut step = Step {
        held: vec![false; nodes.len()],
        events: Vec::new(),
        consumed: BTreeSet::new(),
    };
    for &i in order.iter().rev() {
        let Node::Machine {
            id,
            names,
            inputs,
            transitions,
            state_events,
            ..
        } = &nodes[i]
        else {
            continue;
        };
        let mut events = Vec::new();
        let mut emit = |state: usize, phase| {
            if *state_events {
                events.push(StateEvent {
                    machine: id.clone(),
                    state: names[state].clone(),
                    phase,
                });
            }
        };
        if !states[i].entered {
            states[i].entered = true;
            emit(states[i].active, StatePhase::Enter);
        }
        let active = states[i].active;
        let mut read = BTreeSet::new();
        let taken = transitions.iter().find(|t| {
            read.clear();
            t.from.map_or(t.to != active, |from| from == active)
                && t.exit_time.is_none_or(|exit| states[i].elapsed >= exit)
                && t.condition
                    .holds(parameters, states[inputs[active]].finished, Some(&mut read))
        });
        if let Some(t) = taken {
            step.consumed.append(&mut read);
            emit(active, StatePhase::Exit);
            emit(t.to, StatePhase::Enter);
            enter(&mut states[i], t, active);
            if t.restart {
                restart(nodes, inputs[t.to], states, &mut step);
            }
        }
        states[i].elapsed = (states[i].elapsed + dt).min(f32::MAX);
        emit(states[i].active, StatePhase::Update);
        step.events.append(&mut events);
    }
    step
}
fn enter(state: &mut State, t: &Transition, outgoing: usize) {
    state.active = t.to;
    state.elapsed = 0.;
    state.fade = (t.duration > 0.).then(|| Fade {
        from: state.displayed.clone(),
        elapsed: 0.,
        duration: t.duration,
        curve: t.curve,
        kind: match t.mode {
            Mode::Crossfade => FadeKind::Crossfade,
            Mode::Inertialize => FadeKind::Inertial {
                outgoing,
                offset: None,
            },
        },
    });
}
/// Rewinds every clip and machine that feeds `root`. A rewound machine reports that it
/// leaves its active state; it enters its initial state when it is stepped.
fn restart(nodes: &[Node], root: usize, states: &mut [State], step: &mut Step) {
    let mut pending = vec![root];
    while let Some(i) = pending.pop() {
        if std::mem::replace(&mut step.held[i], true) {
            continue;
        }
        states[i].time = 0.;
        states[i].finished = false;
        states[i].memory = Memory::default();
        if let Node::Machine {
            id,
            names,
            initial,
            state_events,
            ..
        } = &nodes[i]
        {
            if *state_events && states[i].entered {
                step.events.push(StateEvent {
                    machine: id.clone(),
                    state: names[states[i].active].clone(),
                    phase: StatePhase::Exit,
                });
            }
            states[i].active = *initial;
            states[i].elapsed = 0.;
            states[i].fade = None;
            states[i].entered = false;
        }
        pending.extend(nodes[i].inputs());
    }
}
/// The nodes whose poses this update needs: everything except the state an inertialized
/// transition has left, unless another consumer reads it.
pub(super) fn needed(nodes: &[Node], output: usize, states: &[State]) -> Vec<bool> {
    let mut needed = vec![false; nodes.len()];
    let mut pending = vec![output];
    while let Some(i) = pending.pop() {
        if std::mem::replace(&mut needed[i], true) {
            continue;
        }
        let outgoing = match &states[i].fade {
            Some(Fade {
                kind: FadeKind::Inertial { outgoing, .. },
                ..
            }) => Some(*outgoing),
            _ => None,
        };
        pending.extend(
            nodes[i]
                .inputs()
                .into_iter()
                .enumerate()
                .filter(|(slot, _)| Some(*slot) != outgoing)
                .map(|(_, input)| input),
        );
    }
    needed
}
/// The displayed pose of a machine whose active state evaluated to `target`.
pub(super) fn fade(state: &mut State, target: &[LocalPose], dt: f32) -> Result<Vec<LocalPose>> {
    let Some(fade) = &mut state.fade else {
        return Ok(target.to_vec());
    };
    fade.elapsed = (fade.elapsed + dt).min(fade.duration);
    let weight = fade.curve.weight(fade.elapsed / fade.duration);
    let pose = match &mut fade.kind {
        FadeKind::Crossfade => blend_poses(&fade.from, target, weight)?,
        FadeKind::Inertial { offset, .. } => {
            let offset = offset.get_or_insert_with(|| difference(&fade.from, target));
            apply(target, offset, 1. - weight)?
        }
    };
    if fade.elapsed >= fade.duration {
        state.fade = None;
    }
    Ok(pose)
}
fn difference(from: &[LocalPose], to: &[LocalPose]) -> Vec<LocalPose> {
    from.iter()
        .zip(to)
        .map(|(from, to)| LocalPose {
            translation: from.translation - to.translation,
            rotation: (from.rotation * to.rotation.conjugate()).normalize(),
            scale: from.scale - to.scale,
        })
        .collect()
}
fn apply(target: &[LocalPose], offset: &[LocalPose], amount: f32) -> Result<Vec<LocalPose>> {
    target
        .iter()
        .zip(offset)
        .map(|(target, offset)| {
            let pose = LocalPose {
                translation: target.translation + offset.translation * amount,
                rotation: (Quat::IDENTITY.slerp(offset.rotation, amount) * target.rotation)
                    .normalize(),
                scale: target.scale + offset.scale * amount,
            };
            pose.validate()?;
            Ok(pose)
        })
        .collect()
}
