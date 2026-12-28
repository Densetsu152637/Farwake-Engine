//! Preserve physical edge order across browser polls and fixed simulation ticks.
use super::{HEIGHT, WIDTH};
use anyhow::{Result, ensure};
use engine_desktop::SceneFraming;
use engine_project::Runtime;
use engine_project::input::{ActionFrame, ActionMapper, RawInput, binding_registry};
use serde::Deserialize;
use std::collections::{BTreeSet, VecDeque};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

#[cfg(test)]
mod tests;

const INPUT_TIMEOUT: Duration = Duration::from_millis(600);
const MAX_BATCH: usize = 24;
const MAX_PENDING: usize = 32;
static TOKENS: LazyLock<BTreeSet<String>> = LazyLock::new(binding_registry);
type Point = [f32; 2];

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
enum Event {
    Down {
        token: String,
        pointer: Option<Point>,
    },
    Up {
        token: String,
        pointer: Option<Point>,
    },
    Wheel {
        delta: Point,
        pointer: Point,
    },
}

fn valid_pointer([x, y]: Point) -> bool {
    (0.0..=WIDTH as f32).contains(&x) && (0.0..=HEIGHT as f32).contains(&y)
}

impl Event {
    fn valid(&self) -> bool {
        match self {
            Self::Down { token, pointer } | Self::Up { token, pointer } => {
                let mouse = token.starts_with("Mouse:") && !token.starts_with("Mouse:Wheel");
                (token.starts_with("Key:") || mouse)
                    && TOKENS.contains(token)
                    && pointer.is_none_or(valid_pointer)
                    && (!mouse || pointer.is_some() || matches!(self, Self::Up { .. }))
            }
            Self::Wheel { delta, pointer } => {
                valid_pointer(*pointer) && delta.iter().all(|value| value.abs() <= 32.0)
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Sample {
    pub epoch: u64,
    pub sequence: u64,
    focused: bool,
    pointer: Option<Point>,
    events: Vec<Event>,
}

impl Sample {
    pub fn valid(&self) -> bool {
        self.events.len() <= MAX_BATCH
            && (self.focused || self.events.is_empty())
            && self.pointer.is_none_or(valid_pointer)
            && self.events.iter().all(Event::valid)
    }
}

#[derive(Default)]
pub(super) struct Devices {
    last: Option<Instant>,
    primed: bool,
    held: BTreeSet<String>,
    pending: VecDeque<(Instant, Event)>,
    hover: Option<Point>,
    pub pointer: Option<Point>,
}

impl Devices {
    pub fn release(&mut self) {
        self.last = None;
        self.primed = false;
        self.held.clear();
        self.pending.clear();
        self.hover = None;
        self.pointer = None;
    }

    fn expire(&mut self, now: Instant) {
        let stale = |time| now.duration_since(time) >= INPUT_TIMEOUT;
        if self.last.is_some_and(stale)
            || self.pending.front().is_some_and(|(time, _)| stale(*time))
        {
            self.release();
        }
    }

    /// Accept the whole batch or none. An empty heartbeat never revives a stale hold.
    pub fn update(&mut self, sample: Sample, now: Instant) -> bool {
        self.expire(now);
        if !sample.focused {
            self.release();
            return true;
        }
        if self.pending.len() + sample.events.len() > MAX_PENDING {
            return false;
        }
        self.last = Some(now);
        self.hover = sample.pointer;
        self.pending
            .extend(sample.events.into_iter().map(|event| (now, event)));
        true
    }

    fn take(&mut self, now: Instant) -> RawInput {
        self.expire(now);
        if self.last.is_some() && !self.primed {
            // Both ActionMapper and the runtime's InputDevices quarantine held input
            // on refocus. One neutral scheduled tick lets both observe focus first.
            self.primed = true;
            return RawInput::default();
        }
        let mut raw = RawInput {
            focused: self.last.is_some(),
            ..Default::default()
        };
        self.pointer = self.hover;
        // A single ActionFrame cannot express both edges of the same button.
        // Keep the edge's own position until its tick, even after movement or leave.
        if let Some((_, event)) = self.pending.pop_front() {
            match event {
                Event::Down { token, pointer } => {
                    self.pointer = pointer.or(self.hover);
                    self.held.insert(token);
                }
                Event::Up { token, pointer } => {
                    if token.starts_with("Mouse:") {
                        self.pointer = pointer;
                    }
                    self.held.remove(&token);
                }
                Event::Wheel { delta, pointer } => {
                    self.pointer = Some(pointer);
                    raw.wheel = delta;
                }
            }
        }
        raw.down.clone_from(&self.held);
        raw
    }

    fn map_sample(
        &mut self,
        now: Instant,
        camera: &engine_project::Camera2D,
        mapper: &mut ActionMapper,
    ) -> Result<(ActionFrame, RawInput)> {
        let mut raw = self.take(now);
        let (hud, scene) = SceneFraming::default().fit(camera, WIDTH, HEIGHT)?;
        // No current pointer must not target a widget at the framebuffer origin.
        raw.pointer = hud.logical_pointer(self.pointer.unwrap_or([-1.0, -1.0]));
        let mut frame = mapper.sample(&raw);
        frame.pointer_3d = self.pointer.and_then(|point| scene.viewport_pointer(point));
        Ok((frame, raw))
    }

    pub fn sample(
        &mut self,
        runtime: &mut Runtime,
        mapper: &mut ActionMapper,
    ) -> Result<ActionFrame> {
        if mapper.bindings() != runtime.bindings() {
            let validation = mapper.rebind(runtime.bindings().clone(), false);
            ensure!(
                validation.errors.is_empty(),
                "runtime input rebind rejected: {:?}",
                validation.errors
            );
        }
        let (frame, raw) = self.map_sample(Instant::now(), &runtime.extract_camera(), mapper)?;
        runtime
            .app_mut()
            .world_mut()
            .insert_resource(engine_project::remap_ui::RawInputTokens { down: raw.down });
        Ok(frame)
    }
}
