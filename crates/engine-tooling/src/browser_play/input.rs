//! A complete focused device sample plus edges since the preceding request.
use super::{HEIGHT, WIDTH};
use anyhow::{Result, ensure};
use engine_desktop::SceneFraming;
use engine_project::Runtime;
use engine_project::input::{ActionFrame, ActionMapper, RawInput, binding_registry};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

#[cfg(test)]
mod tests;

const INPUT_TIMEOUT: Duration = Duration::from_millis(600);
static TOKENS: LazyLock<BTreeSet<String>> = LazyLock::new(binding_registry);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Sample {
    pub epoch: u64,
    pub sequence: u64,
    focused: bool,
    down: BTreeSet<String>,
    pressed: BTreeSet<String>,
    pointer: Option<[f32; 2]>,
    wheel: [f32; 2],
}

impl Sample {
    pub fn valid(&self) -> bool {
        let mut keys = self.down.iter().chain(&self.pressed);
        self.down.len() + self.pressed.len() <= 64
            && keys.all(|key| {
                (key.starts_with("Key:") || key.starts_with("Mouse:"))
                    && !key.starts_with("Mouse:Wheel")
                    && TOKENS.contains(key)
            })
            && self.pointer.is_none_or(|[x, y]| {
                (0.0..=WIDTH as f32).contains(&x) && (0.0..=HEIGHT as f32).contains(&y)
            })
            && self.wheel.iter().all(|v| v.abs() <= 32.0)
    }
}

#[derive(Default)]
pub(super) struct Devices {
    last: Option<Instant>,
    primed: bool,
    held: BTreeSet<String>,
    blocked: BTreeSet<String>,
    edges: BTreeSet<String>,
    wheel: [f32; 2],
    pub pointer: Option<[f32; 2]>,
}

impl Devices {
    pub fn release(&mut self) {
        self.blocked.append(&mut self.held);
        self.last = None;
        self.primed = false;
        self.edges.clear();
        self.wheel = [0.0; 2];
        self.pointer = None;
    }

    fn expire(&mut self, now: Instant) {
        if self
            .last
            .is_some_and(|last| now.duration_since(last) >= INPUT_TIMEOUT)
        {
            self.release();
        }
    }

    pub fn update(&mut self, sample: Sample, now: Instant) {
        self.expire(now);
        if !sample.focused {
            self.release();
            return;
        }
        // A delayed heartbeat must not turn a key held through a timeout into a press.
        self.blocked
            .retain(|key| sample.down.contains(key) && !sample.pressed.contains(key));
        self.last = Some(now);
        self.held = sample.down;
        self.held.retain(|key| !self.blocked.contains(key));
        self.edges.extend(sample.pressed);
        self.pointer = sample.pointer;
        for (total, step) in self.wheel.iter_mut().zip(sample.wheel) {
            *total = (*total + step).clamp(-32.0, 32.0);
        }
    }

    fn take(&mut self, now: Instant) -> RawInput {
        self.expire(now);
        if self.last.is_some() && !self.primed {
            // Both ActionMapper and the runtime's InputDevices quarantine held
            // input on refocus. Give them one real, neutral simulation tick
            // together. Retain the press edges and wheel for the next tick.
            self.primed = true;
            self.edges.extend(self.held.iter().cloned());
            return RawInput::default();
        }
        let mut down = self.held.clone();
        down.append(&mut self.edges);
        RawInput {
            down,
            focused: self.last.is_some(),
            wheel: std::mem::take(&mut self.wheel),
            ..Default::default()
        }
    }

    pub fn sample(
        &mut self,
        runtime: &mut Runtime,
        mapper: &mut ActionMapper,
    ) -> Result<ActionFrame> {
        let mut raw = self.take(Instant::now());
        let (hud, scene) = SceneFraming::default().fit(&runtime.extract_camera(), WIDTH, HEIGHT)?;
        raw.pointer = hud.logical_pointer(self.pointer.unwrap_or_default());
        if mapper.bindings() != runtime.bindings() {
            let validation = mapper.rebind(runtime.bindings().clone(), false);
            ensure!(
                validation.errors.is_empty(),
                "runtime input rebind rejected: {:?}",
                validation.errors
            );
        }
        let mut frame = mapper.sample(&raw);
        frame.pointer_3d = self.pointer.and_then(|point| scene.viewport_pointer(point));
        runtime
            .app_mut()
            .world_mut()
            .insert_resource(engine_project::remap_ui::RawInputTokens { down: raw.down });
        Ok(frame)
    }
}
