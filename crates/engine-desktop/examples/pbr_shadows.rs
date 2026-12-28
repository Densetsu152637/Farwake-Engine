//! Authored PBR scene: cargo run -p engine-desktop --example pbr_shadows -- [--window|output.png]
use engine_desktop::{OffscreenSprites, RenderLimits, RunOptions, WgpuBackends};
use engine_project::{Project, Runtime};

/// Options for `--window`: the project decides whether it presents on a render thread.
fn window_options(project: &Project) -> RunOptions {
    RunOptions {
        pipelined: project.threading.render_thread,
        ..Default::default()
    }
}

fn main() -> anyhow::Result<()> {
    let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/pbr-shadows/project.json");
    let runtime = Runtime::new(Project::load(project)?)?;
    let output = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "pbr-shadows.png".into());
    if output == "--window" {
        let options = window_options(runtime.project());
        engine_desktop::run(runtime, options)?;
    } else {
        let mut renderer =
            OffscreenSprites::wgpu(WgpuBackends::Primary, 960, 640, RenderLimits::default())?;
        renderer.render_scene(&runtime.extract_scene_frame()?)?;
        image::save_buffer(
            &output,
            &renderer.read_rgba()?,
            960,
            640,
            image::ColorType::Rgba8,
        )?;
        println!("{}: {output}", renderer.backend_description());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_follows_the_project_render_thread_setting() {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/pbr-shadows/project.json");
        let mut project = Project::load(manifest).unwrap();
        for render_thread in [false, true] {
            project.threading.render_thread = render_thread;
            assert_eq!(window_options(&project).pipelined, render_thread);
        }
    }

    /// The lit shader of this scene lost the device with a call of the per-light
    /// path for each light list (RTX 5080, driver 621.47).
    #[test]
    #[ignore = "requires a Vulkan GPU"]
    fn the_scene_with_its_sun_keeps_the_vulkan_device() {
        let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/pbr-shadows/project.json");
        let runtime = Runtime::new(Project::load(project).unwrap()).unwrap();
        let mut renderer =
            OffscreenSprites::wgpu(WgpuBackends::Vulkan, 960, 640, RenderLimits::default())
                .unwrap();
        // Written past the test harness capture, so every run names its adapter.
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), "{}", renderer.backend_description());
        let frame = runtime.extract_scene_frame().unwrap();
        // A lost device fails the next frame or its readback.
        for _ in 0..3 {
            renderer.render_scene(&frame).unwrap();
            let pixels = renderer.read_rgba().unwrap();
            assert!(
                pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[..3] != pixels[..3])
            );
        }
    }
}
