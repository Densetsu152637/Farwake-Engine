//! Authored path-traced scene through both desktop and screenshot entry points.
use engine_desktop::{
    GpuContext, GpuRenderer, OffscreenTarget, RenderLimits, WgpuBackends, WgpuOptions,
    prepare_ray_tracing,
};
use engine_project::{Project, Runtime, rendering3d::*};

fn scene() -> anyhow::Result<SceneRenderFrame> {
    let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/scene-paths/project.json");
    let runtime = Runtime::new(Project::load(project)?)?;
    let frame = runtime.extract_scene_frame()?;
    assert!(
        !runtime.extraction_stats().culled,
        "secondary rays need off-camera draws"
    );
    Ok(frame)
}

#[test]
fn camera_paths_extract_authored_surfaces() -> anyhow::Result<()> {
    let f = scene()?;
    let settings = f.camera3d.unwrap().camera.path_tracing.unwrap();
    assert_eq!(settings.resolution([96, 64])?, [48, 32]);
    assert_eq!(f.lights.len(), 2);
    assert!(f.meshes.iter().any(|d| d.material.glass.is_some()));
    assert!(f.meshes.iter().any(|d| d.material.emissive[1] > 0.));
    assert!(f.meshes.iter().any(|d| d.material.metallic == 1.));
    let grid = f
        .meshes
        .iter()
        .find(|d| d.material.alpha_cutoff.is_some())
        .unwrap();
    assert!(
        grid.texture
            .as_ref()
            .unwrap()
            .pixels
            .chunks(4)
            .any(|pixel| pixel[3] == 0)
    );
    Ok(())
}

fn renderer(f: &SceneRenderFrame) -> anyhow::Result<(GpuRenderer, OffscreenTarget)> {
    let instance = GpuContext::instance_with(WgpuBackends::Vulkan);
    let mut options = WgpuOptions {
        backends: WgpuBackends::Vulkan,
        ..Default::default()
    };
    let request = pollster::block_on(prepare_ray_tracing(&instance, None, &mut options, f));
    assert!(matches!(request, Some(Ok(()))), "{request:?}");
    let gpu = pollster::block_on(GpuContext::request_with_options(instance, None, &options))?;
    let target = OffscreenTarget::new(&gpu, 96, 64)?;
    let mut renderer = GpuRenderer::new(gpu, target.info, RenderLimits::default())?;
    renderer.note_ray_tracing_request(request);
    Ok((renderer, target))
}

fn samples(r: &GpuRenderer, n: u32) {
    let s = r.pipeline_status().path_tracing.as_ref().unwrap();
    assert_eq!(s.fallback_reason, None);
    assert_eq!(s.samples, n);
    assert_eq!(r.pipeline_status().draws, 0);
}

#[test]
#[ignore = "requires Vulkan ray query"]
fn camera_paths_progress_and_restart() -> anyhow::Result<()> {
    let mut f = scene()?;
    let (mut r, t) = renderer(&f)?;
    let start = std::time::Instant::now();
    r.render_scene(&f, &t.view, None)?;
    samples(&r, 1);
    let initial = t.read_rgba(&r.gpu)?;
    assert!(initial.chunks(4).any(|p| p[0] > p[2].saturating_add(25)));
    println!("first desktop frame and readback {:?}", start.elapsed());
    let start = std::time::Instant::now();
    r.render_screenshot(&f, &t.view, None)?;
    samples(&r, 4);
    let still = t.read_rgba(&r.gpu)?;
    println!("three more samples and readback {:?}", start.elapsed());
    r.render_scene(&f, &t.view, None)?;
    samples(&r, 4);
    assert_eq!(t.read_rgba(&r.gpu)?, still);
    let metal = f
        .meshes
        .iter()
        .position(|d| d.material.metallic == 1.)
        .unwrap();
    f.meshes[metal].model[3][1] += 1.;
    r.render_scene(&f, &t.view, None)?;
    samples(&r, 1);
    let moved = t.read_rgba(&r.gpu)?;
    assert_ne!(moved, initial);
    r.render_screenshot(&f, &t.view, None)?;
    samples(&r, 4);
    let after = t.read_rgba(&r.gpu)?;
    assert_ne!(still, after);
    f.lights.clear();
    r.render_scene(&f, &t.view, None)?;
    samples(&r, 1);
    assert_ne!(moved, t.read_rgba(&r.gpu)?);
    r.render_screenshot(&f, &t.view, None)?;
    samples(&r, 4);
    assert_ne!(after, t.read_rgba(&r.gpu)?);
    f.meshes[metal].material.emissive = [1.; 3];
    r.render_scene(&f, &t.view, None)?;
    samples(&r, 1);
    r.render_scene(&f, &t.view, None)?;
    samples(&r, 2);
    f.camera3d.as_mut().unwrap().world[3][0] += 0.1;
    r.render_scene(&f, &t.view, None)?;
    samples(&r, 1);
    r.render_scene(&f, &t.view, None)?;
    samples(&r, 2);
    std::sync::Arc::make_mut(&mut f.meshes[metal].mesh).vertices[0].position[1] += 0.25;
    r.render_scene(&f, &t.view, None)?;
    samples(&r, 1);
    r.render_scene(&f, &t.view, None)?;
    samples(&r, 2);
    r.reset_temporal_history();
    r.render_scene(&f, &t.view, None)?;
    samples(&r, 1);
    r.resize(64, 48)?;
    let smaller = OffscreenTarget::new(&r.gpu, 64, 48)?;
    r.render_scene(&f, &smaller.view, None)?;
    samples(&r, 1);
    // The default 16:9 viewport letterboxes to 64x36 before the balanced preset.
    assert_eq!(
        r.pipeline_status()
            .path_tracing
            .as_ref()
            .unwrap()
            .resolution,
        [32, 18]
    );
    Ok(())
}

#[test]
#[ignore = "requires Vulkan ray query"]
fn camera_paths_empty_scene_falls_back_to_unchanged_disabled_output() -> anyhow::Result<()> {
    let mut f = scene()?;
    f.meshes.clear();
    f.lights.clear();
    let (mut r, t) = renderer(&f)?;
    r.render_scene(&f, &t.view, None)?;
    let fallback = t.read_rgba(&r.gpu)?;
    assert!(
        r.pipeline_status()
            .path_tracing
            .as_ref()
            .unwrap()
            .fallback_reason
            .as_ref()
            .unwrap()
            .contains("meshes")
    );
    f.camera3d.as_mut().unwrap().camera.path_tracing = None;
    r.render_scene(&f, &t.view, None)?;
    assert_eq!(r.pipeline_status().path_tracing, None);
    assert_eq!(t.read_rgba(&r.gpu)?, fallback);
    Ok(())
}

/// Each edit must restart accumulation and change the still image.
#[test]
#[ignore = "requires Vulkan ray query"]
fn camera_paths_surface_light_and_exposure_edits_restart() -> anyhow::Result<()> {
    let mut f = scene()?;
    let (mut r, t) = renderer(&f)?;
    r.render_screenshot(&f, &t.view, None)?;
    let mut previous = t.read_rgba(&r.gpu)?;
    let textured = f.meshes.iter().position(|d| d.texture.is_some()).unwrap();
    let metal = f
        .meshes
        .iter()
        .position(|d| d.material.metallic == 1.)
        .unwrap();
    type Edit = Box<dyn Fn(&mut SceneRenderFrame)>;
    let edits: [(&str, Edit); 5] = [
        (
            "material",
            Box::new(move |f| f.meshes[metal].material.tint = [0.1, 1., 0.1, 1.]),
        ),
        (
            "texture",
            Box::new(move |f| {
                let texture = f.meshes[textured].texture.as_mut().unwrap();
                let texture = std::sync::Arc::make_mut(texture);
                for pixel in texture.pixels.chunks_mut(4) {
                    pixel[0] = 255 - pixel[0];
                    pixel[1] /= 4;
                }
            }),
        ),
        (
            "same-count light",
            Box::new(|f| {
                for light in &mut f.lights {
                    match &mut light.light {
                        engine_project::lights::SceneLight::Directional(l) => {
                            l.color = [1., 0., 0.]
                        }
                        engine_project::lights::SceneLight::Point(l) => l.color = [1., 0., 0.],
                        _ => {}
                    }
                }
            }),
        ),
        (
            "ambient",
            Box::new(|f| f.camera3d.as_mut().unwrap().camera.lighting.ambient += 0.5),
        ),
        (
            "exposure",
            Box::new(|f| f.camera3d.as_mut().unwrap().camera.lighting.exposure *= 0.25),
        ),
    ];
    for (name, edit) in edits {
        edit(&mut f);
        r.render_scene(&f, &t.view, None)?;
        samples(&r, 1);
        r.render_screenshot(&f, &t.view, None)?;
        samples(&r, 4);
        let next = t.read_rgba(&r.gpu)?;
        assert_ne!(next, previous, "{name}");
        previous = next;
    }
    Ok(())
}

#[test]
#[ignore = "requires Vulkan ray query"]
fn camera_paths_first_frame_with_emitters_falls_back() -> anyhow::Result<()> {
    let mut f = scene()?;
    f.particle_emitters = true;
    // The raster fallback must stay unlit: lit raster is unsafe on native Vulkan.
    f.lights.clear();
    for draw in &mut f.meshes {
        draw.material.unlit = true;
        // Glass must be lit.
        draw.material.glass = None;
        draw.material.transparent = false;
    }
    let (mut r, t) = renderer(&f)?;
    r.render_screenshot(&f, &t.view, None)?;
    let status = r.pipeline_status().path_tracing.as_ref().unwrap();
    assert!(
        status
            .fallback_reason
            .as_ref()
            .unwrap()
            .contains("particles")
    );
    Ok(())
}
