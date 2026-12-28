use super::*;

// The left texel survives if either the vertex or material alpha is ignored.
// The right texel is exactly at the cutoff, and must survive.
fn mask(gpu: &GpuContext) -> Result<SceneMesh<'static>> {
    let vertex = |x: f32, z: f32| EngineVertex {
        position: [x, 0.0, z],
        uv: [x * 0.5 + 0.5, 0.5],
        color: [1.0, 1.0, 1.0, 0.5],
        normal: [0.0, 1.0, 0.0],
    };
    let plate = GpuMesh::from_engine_vertices(
        &gpu.device,
        "cutout",
        &[
            vertex(-1.0, -1.0),
            vertex(1.0, -1.0),
            vertex(1.0, 1.0),
            vertex(-1.0, 1.0),
        ],
        &[0, 3, 2, 0, 2, 1],
    )?;
    let mut draw = unlit("a-mask", &plate, Vec3::Y, [1.0, 0.0, 0.0, 0.5], None);
    draw.params.alpha_cutoff = Some(0.25);
    draw.base_color = Some(GpuTexture::rgba8(
        &gpu.device,
        &gpu.queue,
        "coverage",
        [2, 1],
        &[255, 255, 255, 180, 255, 255, 255, 255],
    )?);
    Ok(draw)
}

#[test]
#[ignore = "requires a real GPU adapter"]
fn alpha_cutout_reveals_background_depth_and_tracks_motion_normals_and_compaction() -> Result<()> {
    let mut rig = Rig::new()?;
    let mut view = top_view(8.0, 6.0);
    view.host_needs.motion = true;
    view.host_needs.normals = true;
    let mut plate = mask(&rig.gpu)?;
    let lights = LightList::default();
    plate.world_from_local = Mat4::from_translation(Vec3::new(-0.25, 1.0, 0.0));
    rig.render(&view, std::slice::from_ref(&plate), None, &lights)?;
    plate.world_from_local = Mat4::from_translation(Vec3::Y);
    rig.render(&view, std::slice::from_ref(&plate), None, &lights)?;
    let motion = rig.pipeline.read_motion(view.id)?;
    let normals = rig.pipeline.read_normals(view.id)?;
    assert_eq!(normals.pixel(56, 64), [0.0; 4]);
    assert_eq!(normals.pixel(72, 64), [0.0, 1.0, 0.0, 1.0]);
    assert_eq!(motion.pixel(56, 64)[0], 0.0);
    assert!((motion.pixel(72, 64)[0] + 4.0).abs() < 0.01);
    let background = unlit(
        "z-rear",
        &floor_mesh(&rig.gpu, 1.0),
        Vec3::ZERO,
        GREEN,
        None,
    );
    let solid = unlit(
        "side",
        &floor_mesh(&rig.gpu, 0.25),
        Vec3::X * 3.0,
        GREEN,
        None,
    );
    let metadata = vec![
        flat_meta(1.0, true),
        flat_meta(1.0, false),
        flat_meta(0.25, true),
    ];
    let scene = [plate, background, solid];
    let (_, reference) = rig.render(&view, &scene, None, &lights)?;
    let (report, culled) = rig.render(&view, &scene, Some(&metadata), &lights)?;
    assert_eq!(culled, reference);
    assert!(report.visibility.active);
    assert_eq!(report.visibility.occluders, 1);
    let diagnostic = rig.diagnostic()?.unwrap();
    assert_eq!(diagnostic.coverage(56, 64), 1);
    assert_eq!(diagnostic.coverage(72, 64), 2);
    let hdr = rig.pipeline.read_scene_hdr(view.id)?;
    assert_eq!(hdr.pixel(56, 64), GREEN);
    assert_eq!(hdr.pixel(72, 64), RED);
    Ok(())
}

#[test]
#[ignore = "requires a real GPU adapter"]
fn alpha_cutout_casts_only_on_the_covered_half_in_both_shadow_paths() -> Result<()> {
    let mut rig = Rig::new()?;
    let (lights, _) = lights();
    let view = top_view(8.0, 6.0);
    let plate = mask(&rig.gpu)?;
    let receiver = draw(
        "floor",
        &floor_mesh(&rig.gpu, 4.0),
        Vec3::ZERO,
        Some(VISIBILITY_WGSL),
    );
    let mut metadata = vec![flat_meta(1.0, false), flat_meta(4.0, false)];
    metadata[0].shadow_mesh = Some(plate.mesh.clone());
    let mut meshes = [plate, receiver];
    for visibility in [None, Some(&metadata)] {
        rig.render(&view, &meshes, visibility, &lights)?;
        let hdr = rig.pipeline.read_scene_hdr(view.id)?;
        let lit = hdr.pixel(24, 64)[0];
        let dark = hdr.pixel(40, 64)[0];
        eprintln!("cutout shadow hole {lit}, covered {dark}");
        assert!(lit > 0.9 && dark < 0.1);
    }
    // Keep geometry and view fixed. Solid frames must be reusable on either
    // side, while the first frame after the mask must replace the cutout atlas.
    rig.pipeline.set_shadow_culling(true);
    for (cutoff, reused, hole) in [
        (None, false, false),
        (None, true, false),
        (Some(0.25), false, true),
        (Some(0.0), false, false),
        (Some(0.25), false, true),
        (None, false, false),
        (None, true, false),
    ] {
        meshes[0].params.alpha_cutoff = cutoff;
        rig.render(&view, &meshes, Some(&metadata), &lights)?;
        let stats = rig.pipeline.shadow_stats(view.id).unwrap();
        assert_eq!(stats.reused, reused, "cutoff {cutoff:?}");
        let hdr = rig.pipeline.read_scene_hdr(view.id)?;
        let left = hdr.pixel(24, 64)[0];
        assert!(
            if hole { left > 0.9 } else { left < 0.1 },
            "cutoff {cutoff:?}, shadow {left}"
        );
        assert!(hdr.pixel(40, 64)[0] < 0.1);
    }
    Ok(())
}

#[test]
#[ignore = "requires a real GPU adapter"]
fn alpha_cutout_keeps_opaque_and_blended_defaults_and_threshold_extremes() -> Result<()> {
    let mut rig = Rig::new()?;
    let view = top_view(8.0, 6.0);
    let mut plate = mask(&rig.gpu)?;
    let lights = LightList::default();
    let mut sample = |cutoff, transparent| -> Result<f32> {
        plate.params.alpha_cutoff = cutoff;
        plate.params.transparent = transparent;
        rig.render(&view, std::slice::from_ref(&plate), None, &lights)?;
        Ok(rig.pipeline.read_scene_hdr(view.id)?.pixel(56, 64)[0])
    };
    assert_eq!(sample(None, false)?, 1.0);
    assert_eq!(sample(Some(0.0), false)?, 1.0);
    let empty = sample(Some(1.0), false)?;
    let blend = sample(None, true)?;
    assert!((blend - (empty + (1.0 - empty) * 0.25 * 180.0 / 255.0)).abs() < 0.002);
    assert!(empty < 0.5);
    Ok(())
}
