//! Time to the first lit frame on DirectX 12, with the shader compiler that was used.
//!
//! `cargo run --release -p engine-desktop --example prf_dx12_startup`
//!
//! Opens a DirectX 12 device, creates the renderer with the terrain, foliage and water
//! features, renders the lit `examples/pbr-shadows` scene at 1280 x 720 and reads it back.
//! The time from before the device to the read-back image is printed as one JSON line:
//! `{"compiler":"...","first_lit_frame_ms":...}`. Loading the project is not counted.
//!
//! Without `dxcompiler.dll` beside the executable the compiler is FXC. To measure DXC, set
//! `ENGINE_DXC_PATH` to the absolute path of a `dxcompiler.dll`. See
//! docs/decisions/dx12-shader-compiler.md. Without a DirectX 12 adapter the program says so
//! and measures nothing.

use engine_desktop::{GpuContext, OffscreenSprites, PipelineFeatures, RenderLimits, WgpuBackends};
use engine_project::{Project, Runtime};
use std::time::Instant;

const SIZE: [u32; 2] = [1280, 720];

/// One measured start.
#[derive(Clone, Debug, PartialEq)]
pub struct Measurement {
    /// The shader compiler of the device, as the engine reports it.
    pub compiler: String,
    pub first_lit_frame_ms: f64,
}

impl Measurement {
    pub fn json(&self) -> String {
        serde_json::json!({
            "compiler": self.compiler,
            "first_lit_frame_ms": self.first_lit_frame_ms,
        })
        .to_string()
    }
}

/// Whether this machine has a DirectX 12 adapter.
fn has_dx12() -> bool {
    let instance = GpuContext::instance_with(WgpuBackends::Dx12);
    !pollster::block_on(instance.enumerate_adapters(engine_desktop::wgpu::Backends::DX12))
        .is_empty()
}

/// Measure one start of this process; `None` without a DirectX 12 adapter.
pub fn measure() -> anyhow::Result<Option<Measurement>> {
    if !has_dx12() {
        return Ok(None);
    }
    let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/pbr-shadows/project.json");
    let runtime = Runtime::new(Project::load(project)?)?;
    let frame = runtime.extract_scene_frame()?;

    let start = Instant::now();
    let mut renderer = OffscreenSprites::wgpu(
        WgpuBackends::Dx12,
        SIZE[0],
        SIZE[1],
        RenderLimits::default(),
    )?;
    let gpu_renderer = renderer
        .gpu_renderer()
        .ok_or_else(|| anyhow::anyhow!("not a GPU renderer"))?;
    let mut features = PipelineFeatures::default();
    engine_world_render::register_all(&mut features)
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    gpu_renderer
        .set_features(features)
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    let compiler = gpu_renderer
        .gpu
        .dx12_compiler()
        .ok_or_else(|| anyhow::anyhow!("the device reports no DX12 shader compiler"))?
        .to_string();
    renderer.render_scene(&frame)?;
    let pixels = renderer.read_rgba()?;
    let first_lit_frame_ms = start.elapsed().as_secs_f64() * 1000.0;

    anyhow::ensure!(
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[..3] != pixels[..3]),
        "the frame is one colour, not a lit scene"
    );
    Ok(Some(Measurement {
        compiler,
        first_lit_frame_ms,
    }))
}

/// The whole command: measure and print.
pub fn run() -> anyhow::Result<Option<Measurement>> {
    let measurement = measure()?;
    match &measurement {
        Some(measurement) => println!("{}", measurement.json()),
        None => println!("skipped: no DirectX 12 adapter"),
    }
    Ok(measurement)
}

#[allow(dead_code)] // The graphics test includes this file and calls `run`.
fn main() -> anyhow::Result<()> {
    run().map(drop)
}
