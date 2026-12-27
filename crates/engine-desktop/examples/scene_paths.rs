//! Path-traced scene: cargo run -p engine-desktop --example scene_paths -- [--window | [output.png] [WIDTHxHEIGHT]]
use anyhow::Context;
use engine_desktop::{
    GpuContext, GpuRenderer, OffscreenTarget, RenderLimits, RunOptions, WgpuBackends, WgpuOptions,
    prepare_ray_tracing,
};
use engine_project::{Project, Runtime};

const USAGE: &str = "Usage: scene_paths [--window | [output.png] [WIDTHxHEIGHT]]";

#[derive(Debug, PartialEq)]
enum Mode {
    Window,
    Screenshot { output: String, size: [u32; 2] },
}

fn parse(args: &[String]) -> anyhow::Result<Mode> {
    if args == ["--window"] {
        return Ok(Mode::Window);
    }
    anyhow::ensure!(
        args.len() <= 2 && !args.iter().any(|a| a.starts_with('-')),
        USAGE
    );
    let size = match args.get(1) {
        None => [960, 540],
        Some(text) => {
            let (width, height) = text.split_once('x').context(USAGE)?;
            [
                width.parse().context(USAGE)?,
                height.parse().context(USAGE)?,
            ]
        }
    };
    let output = args.first().cloned().unwrap_or("scene-paths.png".into());
    Ok(Mode::Screenshot { output, size })
}

fn main() -> anyhow::Result<()> {
    let mode = parse(&std::env::args().skip(1).collect::<Vec<_>>())?;
    let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/scene-paths/project.json");
    let runtime = Runtime::new(Project::load(project)?)?;
    match mode {
        Mode::Window => {
            let options = RunOptions {
                pipelined: runtime.project().threading.render_thread,
                ..Default::default()
            };
            engine_desktop::run_with_wgpu_backends(runtime, options, Some(WgpuBackends::Vulkan))?;
        }
        Mode::Screenshot { output, size } => screenshot(&runtime, &output, size)?,
    }
    Ok(())
}

/// Accumulate the camera's samples and write one PNG. Fails on a raster fallback.
fn screenshot(runtime: &Runtime, output: &str, [width, height]: [u32; 2]) -> anyhow::Result<()> {
    let frame = runtime.extract_scene_frame()?;
    let instance = GpuContext::instance_with(WgpuBackends::Vulkan);
    let mut options = WgpuOptions {
        backends: WgpuBackends::Vulkan,
        ..Default::default()
    };
    let request = pollster::block_on(prepare_ray_tracing(&instance, None, &mut options, &frame));
    let gpu = pollster::block_on(GpuContext::request_with_options(instance, None, &options))?;
    let target = OffscreenTarget::new(&gpu, width, height)?;
    let mut renderer = GpuRenderer::new(gpu, target.info, RenderLimits::default())?;
    renderer.note_ray_tracing_request(request);
    renderer.render_screenshot(&frame, &target.view, None)?;
    let status = renderer
        .pipeline_status()
        .path_tracing
        .clone()
        .context("the camera does not request path tracing")?;
    if let Some(reason) = status.fallback_reason {
        anyhow::bail!("path tracing fell back to raster: {reason}");
    }
    image::save_buffer(
        output,
        &target.read_rgba(&renderer.gpu)?,
        width,
        height,
        image::ColorType::Rgba8,
    )?;
    println!("{} samples: {output}", status.samples);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_choose_the_mode_and_size() {
        let run = |args: &[&str]| parse(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>());
        assert_eq!(run(&["--window"]).unwrap(), Mode::Window);
        assert_eq!(
            run(&["a.png", "96x64"]).unwrap(),
            Mode::Screenshot {
                output: "a.png".into(),
                size: [96, 64]
            }
        );
        for bad in [&["--help"][..], &["a.png", "96"], &["a", "1x1", "b"]] {
            assert!(run(bad).is_err(), "{bad:?}");
        }
    }
}
