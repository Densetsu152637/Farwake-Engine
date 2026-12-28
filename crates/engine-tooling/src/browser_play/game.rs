//! One live native runtime and offscreen renderer per Play generation.
use super::{HEIGHT, ProjectSource, WIDTH, input::Devices};
use crate::boundary::into_anyhow;
use crate::runtime_entry::play_channel;
use crate::runtime_entry::screenshot::{Offscreen, open_offscreen, publish_status};
use anyhow::Result;
use engine_audio::{AudioConfig, AudioEngine};
use engine_desktop::FIXED_DELTA;
use engine_project::{ActionFrame, Project, Runtime, input::ActionMapper};
use serde::Serialize;

#[derive(Default, Serialize)]
pub(super) struct Details {
    pub project_name: String,
    pub scene_id: String,
    pub ticks: u64,
    pub active_scripts: usize,
    pub last_action: Option<String>,
    pub pointer: Option<[f32; 2]>,
}

pub(super) struct Game {
    runtime: Runtime,
    audio: AudioEngine,
    gpu: Offscreen,
    mapper: ActionMapper,
    pub devices: Devices,
}

impl ProjectSource {
    /// Load a fresh configured runtime before opening any audio or graphics devices.
    pub(super) fn load_runtime(&self) -> Result<Runtime> {
        let mut runtime = Runtime::new(Project::load(&self.manifest)?)?;
        play_channel::configure_without_channel(|| (self.configure)(runtime.app_mut()))
            .map_err(into_anyhow)?;
        runtime.set_user_data_root(self.saves.clone())?;
        Ok(runtime)
    }
}

impl Game {
    pub fn project_name(&self) -> &str {
        &self.runtime.project().name
    }

    pub fn open(source: &ProjectSource) -> Result<Self> {
        let backends = engine_desktop::resolve_backends_from_environment(None)?;
        let mut runtime = source.load_runtime()?;
        let mut audio = AudioEngine::offline(AudioConfig::default())?;
        let initialized = (|| -> Result<_> {
            runtime.set_audio(audio.control())?;
            engine_desktop::configure_acoustics(&mut runtime, true, None)?;
            engine_desktop::install_default_ui_features(runtime.app_mut())?;
            engine_desktop::install_default_render_features(runtime.app_mut())?;
            runtime.start()?;
            let mapper = ActionMapper::new(runtime.bindings().clone())?;
            let gpu = open_offscreen(&mut runtime, [WIDTH, HEIGHT], backends)?;
            Ok((mapper, gpu))
        })();
        let (mapper, gpu) = initialized.inspect_err(|_| {
            let _ = runtime.stop();
            audio.shutdown();
        })?;
        Ok(Self {
            runtime,
            audio,
            gpu,
            mapper,
            devices: Devices::default(),
        })
    }

    pub fn tick(&mut self, details: &mut Details) -> Result<bool> {
        if self.runtime.app().stop_requested() {
            return Ok(false);
        }
        let input = self.devices.sample(&mut self.runtime, &mut self.mapper)?;
        details.pointer = self.devices.pointer;
        self.runtime.tick(FIXED_DELTA as f32, input)?;
        // Display the gameplay-facing frame after device filtering and UI capture.
        let delivered = self.runtime.app().world().resource::<ActionFrame>();
        if let Some(action) = delivered.pressed.first() {
            details.last_action = Some(action.clone());
        }
        self.audio.mix(&mut [0.0_f32; 1600])?;
        details.ticks += 1;
        Ok(!self.runtime.app().stop_requested())
    }

    pub fn render(&mut self, details: &mut Details) -> Result<Vec<u8>> {
        let frame = self.runtime.extract_scene_frame()?;
        let Offscreen {
            renderer, target, ..
        } = &mut self.gpu;
        renderer.render_scene(
            &frame,
            &target.view,
            Some(self.runtime.app().render_world()),
        )?;
        publish_status(self.runtime.app_mut().world_mut(), renderer);
        let pixels = target.read_rgba(&renderer.gpu)?;
        let snapshot = self.runtime.try_snapshot()?;
        details.scene_id = snapshot.scene.id;
        details.ticks = snapshot.ticks;
        details.active_scripts = snapshot.active_scripts;
        Ok(pixels)
    }

    pub fn close(mut self) -> Result<()> {
        let result = self.runtime.stop();
        self.audio.shutdown();
        result?;
        Ok(())
    }
}
