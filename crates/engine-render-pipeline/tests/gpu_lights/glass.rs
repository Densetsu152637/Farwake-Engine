use super::*;

fn panel(
    gpu: &GpuContext,
    id: &'static str,
    center: Vec3,
    half: f32,
    rgb: Vec3,
) -> SceneMesh<'static> {
    let mut plate = draw(
        id,
        &floor_mesh(gpu, half),
        Mat4::from_translation(center),
        None,
    );
    plate.params.unlit = true;
    plate.params.tint = rgb.extend(1.0).to_array();
    plate
}

fn pane(gpu: &GpuContext) -> SceneMesh<'static> {
    let mut pane = draw(
        "glass",
        &floor_mesh(gpu, 3.0),
        Mat4::from_translation(Vec3::Y) * Mat4::from_rotation_z(0.8),
        None,
    );
    pane.params.transparent = true;
    pane.params.glass = Some(Glass {
        transmission: 1.0,
        thickness: 1.0,
        ..Default::default()
    });
    pane
}

fn view() -> ViewData {
    let mut view = top_view([65, 65], Vec3::ZERO, 6.0, 4.0);
    view.ambient = Vec3::ZERO;
    view
}

#[test]
#[ignore = "requires a GPU adapter"]
fn glass_snapshot_displaces_opaque_color_and_rejects_edges_and_foreground() -> Result<()> {
    let gpu = gpu()?;
    let mut pipeline = ScenePipeline::new(gpu.clone())?;
    let mut scene = vec![
        panel(&gpu, "red", Vec3::NEG_X * 2.0, 2.0, Vec3::X),
        panel(&gpu, "green", Vec3::X * 2.0, 2.0, Vec3::Y),
        pane(&gpu),
    ];
    let mut sample = |meshes: &[SceneMesh<'_>]| -> Result<HdrImage> {
        Ok(render(&mut pipeline, &view(), meshes, &LightList::default())?.0)
    };
    // A clamp-to-edge implementation would incorrectly pull blue into x=63.
    let last = floor_point(&view(), 64, 32) + Vec3::Y * 0.1;
    scene.push(panel(&gpu, "border", last, 0.025, Vec3::Z));
    let base = sample(&scene[..2])?;
    assert_eq!(base.pixel(29, 32), [1.0, 0.0, 0.0, 1.0]);
    let bent = sample(&scene)?;
    let through = bent.pixel(29, 32);
    let edge = bent.pixel(63, 32);
    eprintln!("refracted {through:?}, edge {edge:?}");
    assert!(through[1] > 0.95 && through[0] == 0.0);
    assert_eq!(edge, through);
    assert!(bent.pixel(64, 32)[2] > 0.95);
    scene.pop();
    let settings = scene[2].params.glass.unwrap();
    for g in [
        Glass {
            quality: GlassQuality::Blend,
            ..settings
        },
        Glass {
            ior: 1.0,
            ..settings
        },
        Glass {
            thickness: 0.0,
            ..settings
        },
    ] {
        scene[2].params.glass = Some(g);
        let straight = sample(&scene)?.pixel(29, 32);
        assert!(straight[0] > 0.95 && straight[1] == 0.0, "{straight:?}");
    }
    scene[2].params.glass = Some(settings);
    // The shifted sample hits an opaque blue object in front of the pane.
    scene.push(panel(
        &gpu,
        "blue",
        Vec3::new(0.15, 2.0, 0.0),
        0.12,
        Vec3::Z,
    ));
    let guarded = sample(&scene)?;
    let pixel = guarded.pixel(29, 32);
    assert!(
        pixel[0] > 0.95 && pixel[1] == 0.0 && pixel[2] == 0.0,
        "{pixel:?}"
    );
    assert_eq!(guarded.pixel(34, 32), [0.0, 0.0, 1.0, 1.0]);
    // Transparent objects drawn behind this pane do not enter the snapshot.
    scene.pop();
    let mut rear = panel(&gpu, "rear", Vec3::Y * 0.25, 1.0, Vec3::Z);
    rear.params.transparent = true;
    scene.push(rear);
    assert_eq!(sample(&scene)?.pixel(29, 32), through);
    Ok(gpu.check_errors()?)
}

#[test]
#[ignore = "requires a GPU adapter"]
fn glass_absorbs_per_metre_reflects_light_and_preserves_zero_weight() -> Result<()> {
    let gpu = gpu()?;
    let mut pipeline = ScenePipeline::new(gpu.clone())?;
    let mut scene = [panel(&gpu, "rear", Vec3::ZERO, 3.0, Vec3::ONE), pane(&gpu)];
    scene[1].world_from_local = Mat4::from_translation(Vec3::Y);
    let mut center = |meshes: &[SceneMesh<'_>], lights: &LightList| -> Result<[f32; 4]> {
        Ok(render(&mut pipeline, &view(), meshes, lights)?
            .0
            .pixel(32, 32))
    };
    let dark = LightList::default();
    let glass = Glass {
        transmission: 1.0,
        thickness: 1.0,
        absorption: [0.0, std::f32::consts::LN_2, std::f32::consts::LN_2 * 2.0],
        ..Default::default()
    };
    for thickness in [1.0, 2.0] {
        scene[1].params.glass = Some(Glass { thickness, ..glass });
        let color = center(&scene, &dark)?;
        eprintln!("thickness {thickness} color {color:?}");
        for (c, k) in color.into_iter().zip(glass.absorption) {
            assert!((c - 0.96 * (-k * thickness).exp()).abs() < 0.001);
        }
    }
    scene[0].params.tint = [0.0, 0.0, 0.0, 1.0];
    let lights = LightList {
        lights: vec![Light::directional(Vec3::NEG_Y, Vec3::ONE, 1.0)],
    };
    let reflected = center(&scene, &lights)?;
    assert!(reflected[0] > 0.01 && reflected[0] == reflected[1]);
    scene[1].params.tint[3] = 0.4;
    scene[1].params.glass = None;
    let plain = center(&scene, &lights)?;
    scene[1].params.glass = Some(Glass {
        transmission: 0.0,
        ..glass
    });
    assert_eq!(center(&scene, &lights)?, plain);
    Ok(gpu.check_errors()?)
}
