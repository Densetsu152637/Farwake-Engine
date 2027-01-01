//! Compare the material resources and final pixels of the same desktop draw.

use super::*;
use crate::{GpuRenderer, OffscreenTarget, RenderLimits};
use engine_project::content::graphics::load_for_render;
use wgpu::TextureFormat;

const SIDE: u32 = 128;

#[test]
#[ignore = "needs a GPU with BC texture compression"]
fn bc7_scene_payload_and_image_error() {
    let gpu = GpuContext::headless_with_options(&WgpuOptions::default()).unwrap();
    let adapter = gpu.adapter.get_info();
    println!("adapter={} backend={:?}", adapter.name, adapter.backend);
    assert!(
        gpu.device
            .features()
            .contains(wgpu::Features::TEXTURE_COMPRESSION_BC),
        "measurement requires BC texture compression"
    );
    let target = OffscreenTarget::new(&gpu, SIDE, SIDE).unwrap();
    let mut renderer = GpuRenderer::new(gpu, target.info, RenderLimits::default()).unwrap();
    let (_dir, project) = block_texture_project();
    let runtime = engine_project::Runtime::new(project.clone()).unwrap();
    let mut frame = runtime.extract_scene_frame().unwrap();
    assert_eq!(frame.meshes.len(), 1);
    frame.sprites.camera.logical_size = [SIDE; 2];
    frame.meshes[0].material.unlit = true;
    let (stats, bare) = render(&mut renderer, &target, &frame);
    assert_eq!(stats.texture_uploads, 0);

    cook(&project, "colour").unwrap();
    let (colour, attachment) = load_for_render(&project, "colour").unwrap();
    let attachment = attachment.expect("cooked colour texture");
    frame.meshes[0].texture = Some(colour);
    let bc7 = measure(&mut renderer, &target, &frame, TextureFormat::Bc7RgbaUnorm);
    // Keep the device, frame and decoded pixels fixed. Only the attachment goes away.
    drop(attachment);
    let rgba = measure(
        &mut renderer,
        &target,
        &frame,
        TextureFormat::Rgba8UnormSrgb,
    );
    renderer.gpu.check_errors().unwrap();
    check_image_error(&bare, &rgba, &bc7);
}

fn render(
    renderer: &mut GpuRenderer,
    target: &OffscreenTarget,
    frame: &SceneRenderFrame,
) -> (RenderStats, Vec<u8>) {
    let stats = renderer.render_scene(frame, &target.view, None).unwrap();
    let pixels = target.read_rgba(&renderer.gpu).unwrap();
    assert_eq!(pixels.len(), (SIDE * SIDE * 4) as usize);
    (stats, pixels)
}

fn measure(
    renderer: &mut GpuRenderer,
    target: &OffscreenTarget,
    frame: &SceneRenderFrame,
    expected: TextureFormat,
) -> Vec<u8> {
    let source = frame.meshes[0].texture.as_ref().unwrap();
    let key = address(source);
    let before = renderer
        .uploads
        .textures
        .get(&key)
        .map_or(0, |t| t.queued_bytes);
    let (stats, pixels) = render(renderer, target, frame);
    assert_eq!((stats.texture_uploads, stats.cached_textures), (1, 1));
    let cached = &renderer.uploads.textures[&key];
    let texture = match (&cached.rgba8, &cached.compressed) {
        (Some(texture), None) | (None, Some((_, texture))) => &texture.texture,
        _ => panic!("expected one resident representation of colour"),
    };
    let format = texture.format();
    assert_eq!(format, expected);
    let mip_bytes = read_mips(&renderer.gpu, texture, source);
    let resident_bytes: usize = mip_bytes.iter().sum();
    let after = cached.queued_bytes;
    let upload_bytes = after - before;
    assert_eq!(upload_bytes, resident_bytes);

    let (warm, warm_pixels) = render(renderer, target, frame);
    let warm_bytes = renderer.uploads.textures[&key].queued_bytes - after;
    assert_eq!(
        (warm.texture_uploads, warm.cached_textures, warm_bytes),
        (0, 1, 0)
    );
    assert!(pixels == warm_pixels, "cached draw changed the image");
    println!(
        "colour format={format:?} mip_bytes={mip_bytes:?} resident_bytes={resident_bytes} \
         upload_bytes={upload_bytes} warm_upload_bytes={warm_bytes}"
    );
    pixels
}

// Count the tightly packed bytes actually read back, independently of the upload counter.
fn read_mips(gpu: &GpuContext, texture: &wgpu::Texture, source: &Arc<Texture>) -> Vec<usize> {
    let size = [texture.width(), texture.height()];
    assert_eq!(size, [32, 16]);
    if texture.format() == TextureFormat::Rgba8UnormSrgb {
        assert_eq!(texture.mip_level_count(), 1);
        let bytes = engine_render_wgpu::read_texture_rgba(gpu, texture, size[0], size[1]).unwrap();
        assert_eq!(bytes, source.pixels);
        assert_eq!(bytes.len(), 2_048);
        return vec![bytes.len()];
    }
    let blocks = cooked(source).unwrap();
    assert_eq!(blocks.format, BlockFormat::Bc7);
    assert_eq!((texture.mip_level_count(), blocks.levels.len()), (6, 6));
    let sizes: Vec<_> = (0..texture.mip_level_count())
        .map(|level| {
            let grid = size.map(|side| (side >> level).max(1).div_ceil(4));
            let bytes = read_level(gpu, texture, level, grid);
            assert_eq!(bytes, blocks.levels[level as usize], "mip {level}");
            bytes.len()
        })
        .collect();
    assert_eq!(sizes, [512, 128, 32, 16, 16, 16]);
    sizes
}

fn check_image_error(bare: &[u8], rgba: &[u8], bc7: &[u8]) {
    const MAX_RGB_RMSE: f64 = 8.0;
    let mut pixels = 0;
    let mut squares = 0_u64;
    let mut missing_squares = 0_u64;
    let mut max_error = 0;
    for ((control, reference), sample) in bare
        .as_chunks::<4>()
        .0
        .iter()
        .zip(rgba.as_chunks::<4>().0)
        .zip(bc7.as_chunks::<4>().0)
    {
        // The background must agree, but must not dilute the texture error.
        if reference[..3] == control[..3] {
            assert_eq!(sample, reference, "background changed");
            continue;
        }
        pixels += 1;
        for channel in 0..3 {
            let error = reference[channel].abs_diff(sample[channel]);
            squares += u64::from(error).pow(2);
            max_error = max_error.max(error);
            missing_squares += u64::from(reference[channel].abs_diff(control[channel])).pow(2);
        }
    }
    assert!(pixels >= 1_024, "texture affected only {pixels} pixels");
    let rmse = |sum: u64| (sum as f64 / f64::from(pixels * 3)).sqrt();
    let error = rmse(squares);
    let missing = rmse(missing_squares);
    println!(
        "pixels={pixels} rgb_rmse={error:.4} max_error={max_error} \
         missing_texture_rmse={missing:.4} bound={MAX_RGB_RMSE}"
    );
    assert!(missing > MAX_RGB_RMSE, "missing texture escaped detection");
    assert!(
        error > 0.0,
        "expected lossy differences on the colour gradient"
    );
    assert!(error <= MAX_RGB_RMSE, "BC7 image error exceeds the bound");
}
