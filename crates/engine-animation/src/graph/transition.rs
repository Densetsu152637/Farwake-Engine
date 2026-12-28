//! State machine transitions: bounded compound conditions, exit time, blend curves and modes.
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Deepest nesting of conditions in one transition. The shared graph validator also bounds
/// the depth and entry count of the whole `transitions` value.
pub const MAX_CONDITION_DEPTH: usize = 4;
/// Most terms (groups and leaves together) in one transition condition.
pub const MAX_CONDITION_TERMS: usize = 32;
/// Diagnostic code of a graph that exceeds a stated cap.
pub const LIMIT_CODE: &str = "animation.graph.limit";

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Operator {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
}
impl Operator {
    fn holds(self, a: &Value, b: &Value) -> bool {
        let equal = || a == b || a.as_f64().zip(b.as_f64()).is_some_and(|(a, b)| a == b);
        match self {
            Self::Eq => equal(),
            Self::Ne => !equal(),
            Self::Gt => a.as_f64() > b.as_f64(),
            Self::Ge => a.as_f64() >= b.as_f64(),
            Self::Lt => a.as_f64() < b.as_f64(),
            Self::Le => a.as_f64() <= b.as_f64(),
        }
    }
}
#[derive(Clone, Debug)]
pub(super) enum Condition {
    Always,
    Compare {
        parameter: String,
        op: Operator,
        value: Value,
    },
    Trigger(String),
    ClipFinished,
    All(Vec<Condition>),
    Any(Vec<Condition>),
    Not(Box<Condition>),
}
impl Condition {
    pub fn holds(&self, parameters: &BTreeMap<String, Value>, finished: bool) -> bool {
        match self {
            Self::Always => true,
            Self::Compare {
                parameter,
                op,
                value,
            } => op.holds(&parameters[parameter], value),
            Self::Trigger(name) => parameters[name] == Value::Bool(true),
            Self::ClipFinished => finished,
            Self::All(terms) => terms.iter().all(|t| t.holds(parameters, finished)),
            Self::Any(terms) => terms.iter().any(|t| t.holds(parameters, finished)),
            Self::Not(term) => !term.holds(parameters, finished),
        }
    }
    /// The set triggers this condition reads outside `not`; taking the transition consumes them.
    pub fn set_triggers(&self, parameters: &BTreeMap<String, Value>, out: &mut BTreeSet<String>) {
        match self {
            Self::Trigger(name) if parameters[name] == Value::Bool(true) => {
                out.insert(name.clone());
            }
            Self::All(terms) | Self::Any(terms) => {
                for term in terms {
                    term.set_triggers(parameters, out);
                }
            }
            _ => {}
        }
    }
}
/// Shape of the blend weight over a transition's duration.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Curve {
    #[default]
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
}
impl Curve {
    pub fn weight(self, t: f32) -> f32 {
        let t = t.clamp(0., 1.);
        match self {
            Self::Linear => t,
            Self::EaseIn => t * t,
            Self::EaseOut => t * (2. - t),
            Self::EaseInOut => t * t * (3. - 2. * t),
        }
    }
}
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Mode {
    #[default]
    Crossfade,
    Inertialize,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TransitionDocument {
    pub from: String,
    pub to: String,
    parameter: Option<String>,
    op: Option<Operator>,
    value: Option<Value>,
    condition: Option<Value>,
    exit_time: Option<f32>,
    duration: f32,
    #[serde(default)]
    curve: Curve,
    #[serde(default)]
    mode: Mode,
    #[serde(default)]
    restart: bool,
}
#[derive(Clone, Debug)]
pub(super) struct Transition {
    /// Source state; `None` is any state.
    pub from: Option<usize>,
    pub to: usize,
    pub condition: Condition,
    pub exit_time: Option<f32>,
    pub duration: f32,
    pub curve: Curve,
    pub mode: Mode,
    pub restart: bool,
}
/// Why a condition was rejected.
pub(super) enum Rejected {
    Invalid(&'static str),
    Limit(&'static str),
}
const INVALID: Rejected = Rejected::Invalid("invalid transition condition, state or duration");

impl TransitionDocument {
    pub fn compile(
        self,
        from: Option<usize>,
        to: usize,
        parameters: &BTreeMap<String, Value>,
    ) -> Result<Transition, Rejected> {
        let flat = match (self.parameter, self.op, self.value) {
            (Some(parameter), Some(op), Some(value)) => {
                Some(compare(parameters, parameter, op, value)?)
            }
            (None, None, None) => None,
            _ => return Err(INVALID),
        };
        let condition = match (flat, self.condition) {
            (Some(flat), None) => flat,
            (None, Some(authored)) => parse(&authored, parameters, 1, &mut 0)?,
            (None, None) if self.exit_time.is_some() => Condition::Always,
            _ => return Err(INVALID),
        };
        let seconds = |v: f32| v.is_finite() && (0.0..=60.).contains(&v);
        if from == Some(to) || !seconds(self.duration) || !self.exit_time.is_none_or(seconds) {
            return Err(INVALID);
        }
        Ok(Transition {
            from,
            to,
            condition,
            exit_time: self.exit_time,
            duration: self.duration,
            curve: self.curve,
            mode: self.mode,
            restart: self.restart,
        })
    }
}
fn compare(
    parameters: &BTreeMap<String, Value>,
    parameter: String,
    op: Operator,
    value: Value,
) -> Result<Condition, Rejected> {
    let default = parameters
        .get(&parameter)
        .ok_or(Rejected::Invalid("unknown transition parameter"))?;
    if default.is_array()
        || !super::compile::valid_parameter(default, &value)
        || (default.is_boolean() && !matches!(op, Operator::Eq | Operator::Ne))
    {
        return Err(INVALID);
    }
    Ok(Condition::Compare {
        parameter,
        op,
        value,
    })
}
fn parse(
    authored: &Value,
    parameters: &BTreeMap<String, Value>,
    depth: usize,
    terms: &mut usize,
) -> Result<Condition, Rejected> {
    if depth > MAX_CONDITION_DEPTH {
        return Err(Rejected::Limit("transition condition is nested too deeply"));
    }
    *terms += 1;
    if *terms > MAX_CONDITION_TERMS {
        return Err(Rejected::Limit("transition condition has too many terms"));
    }
    let object = authored.as_object().ok_or(INVALID)?;
    if object.contains_key("parameter") {
        if object.len() != 3 {
            return Err(INVALID);
        }
        let parameter = object["parameter"].as_str().ok_or(INVALID)?.to_owned();
        let op = object
            .get("op")
            .and_then(|op| Operator::deserialize(op).ok())
            .ok_or(INVALID)?;
        let value = object.get("value").ok_or(INVALID)?.clone();
        return compare(parameters, parameter, op, value);
    }
    let mut entries = object.iter();
    let (Some((key, value)), None) = (entries.next(), entries.next()) else {
        return Err(INVALID);
    };
    let mut group = |value: &Value| {
        let list = value
            .as_array()
            .filter(|list| !list.is_empty())
            .ok_or(INVALID)?;
        list.iter()
            .map(|term| parse(term, parameters, depth + 1, terms))
            .collect::<Result<Vec<_>, _>>()
    };
    Ok(match key.as_str() {
        "all" => Condition::All(group(value)?),
        "any" => Condition::Any(group(value)?),
        "not" => Condition::Not(Box::new(parse(value, parameters, depth + 1, terms)?)),
        "trigger" => {
            let name = value.as_str().ok_or(INVALID)?;
            if parameters.get(name) != Some(&Value::Bool(false)) {
                return Err(Rejected::Invalid(
                    "a trigger needs a bool variable that defaults to false",
                ));
            }
            Condition::Trigger(name.to_owned())
        }
        "clip_finished" if value == &Value::Bool(true) => Condition::ClipFinished,
        _ => return Err(INVALID),
    })
}
