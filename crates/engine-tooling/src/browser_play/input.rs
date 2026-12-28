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
    held: BTreeSet<String>,
    edges: BTreeSet<String>,
    wheel: [f32; 2],
    pub pointer: Option<[f32; 2]>,
}

impl Devices {
    pub fn update(&mut self, sample: Sample, now: Instant) {
        if !sample.focused {
            *self = Self::default();
            return;
        }
        self.last = Some(now);
        self.held = sample.down;
        self.edges.extend(sample.pressed);
        self.pointer = sample.pointer;
        for (total, step) in self.wheel.iter_mut().zip(sample.wheel) {
            *total = (*total + step).clamp(-32.0, 32.0);
        }
    }

    fn take(&mut self, now: Instant) -> RawInput {
        if self
            .last
            .is_some_and(|last| now.duration_since(last) >= INPUT_TIMEOUT)
        {
            *self = Self::default();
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
        let mut frame = map_actions(mapper, &raw);
        frame.pointer_3d = self.pointer.and_then(|point| scene.viewport_pointer(point));
        runtime
            .app_mut()
            .world_mut()
            .insert_resource(engine_project::remap_ui::RawInputTokens { down: raw.down });
        Ok(frame)
    }
}

fn map_actions(mapper: &mut ActionMapper, raw: &RawInput) -> ActionFrame {
    let frame = mapper.sample(raw);
    // The browser clears its held set on blur. Prime a neutral focus sample
    // so the first new physical press after refocus survives quarantine.
    if !raw.focused {
        mapper.sample(&RawInput::default());
    }
    frame
}
