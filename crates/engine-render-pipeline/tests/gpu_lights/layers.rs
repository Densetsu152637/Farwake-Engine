use super::*;

fn layered() -> MaterialLayers {
    MaterialLayers {
        clear_coat: 1.0,
        coat_roughness: 0.0,
        sheen: 1.0,
        sheen_tint: [1.0, 0.0, 0.0],
    }
}

#[test]
#[ignore = "requires a GPU adapter"]
fn surface_layers_grazing_tint_roughness_and_zero_weight_parity() -> Result<()> {
    let gpu = gpu()?;
    let mut pipeline = ScenePipeline::new(gpu.clone())?;
    let mut view = top_view([65, 65], Vec3::ZERO, 4.0, 2.0);
    view.ambient = Vec3::ZERO;
    let floor = floor_mesh(&gpu, 1.0);
    let lights = LightList {
        lights: vec![Light::directional(Vec3::NEG_Y, Vec3::ONE, 1.0)],
    };
    let mut sample = |cosine: f32, layers, unlit| -> Result<Vec3> {
        let mut mesh = draw("test", &floor, Mat4::from_rotation_z(cosine.acos()), None);
        mesh.params.layers = layers;
        mesh.params.unlit = unlit;
        let image = render(&mut pipeline, &view, &[mesh], &lights)?.0;
        let rgb = Vec3::from_array(image.pixel(32, 32)[..3].try_into().unwrap());
        assert!(rgb.is_finite() && rgb.min_element() >= 0.0);
        Ok(rgb)
    };
    let disabled = MaterialLayers {
        clear_coat: 0.0,
        sheen: 0.0,
        ..layered()
    };
    let fabric = MaterialLayers {
        clear_coat: 0.0,
        ..layered()
    };
    let coat = MaterialLayers {
        sheen: 0.0,
        ..layered()
    };
    for cosine in [1.0, 0.2] {
        assert_eq!(
            sample(cosine, None, false)?,
            sample(cosine, Some(disabled), false)?
        );
        assert_eq!(
            sample(cosine, None, true)?,
            sample(cosine, Some(layered()), true)?
        );
    }
    let base = sample(1.0, None, false)?;
    let smooth = sample(1.0, Some(coat), false)?;
    let rough = sample(
        1.0,
        Some(MaterialLayers {
            coat_roughness: 1.0,
            ..coat
        }),
        false,
    )?;
    eprintln!("front base {base}, smooth {smooth}, rough {rough}");
    assert!(smooth.x > base.x + 1.0);
    // A rough dielectric at normal incidence reserves 4% of the substrate
    // and reflects 0.04/(4*pi) for a unit directional source.
    assert!((rough.x - (0.96 * base.x + 0.01 / std::f32::consts::PI)).abs() < 0.001);
    assert_eq!(sample(1.0, Some(fabric), false)?, base);
    let side = sample(0.2, None, false)?;
    let cloth = sample(0.2, Some(fabric), false)?;
    let combined = sample(0.2, Some(layered()), false)?;
    eprintln!("grazing base {side}, cloth {cloth}, both {combined}");
    assert!(cloth.x > side.x && cloth.y < side.y && cloth.z == cloth.y);
    assert!((cloth.y - 0.36 * side.y).abs() < 0.001);
    assert!(combined.x > combined.y && combined.x < cloth.x);
    Ok(gpu.check_errors()?)
}

#[test]
#[ignore = "requires a GPU adapter"]
fn surface_layers_share_shadow_visibility_and_preserve_emission() -> Result<()> {
    let gpu = gpu()?;
    let mut pipeline = ScenePipeline::new(gpu.clone())?;
    let mut view = top_view([65, 65], Vec3::ZERO, 5.0, 4.0);
    view.ambient = Vec3::ZERO;
    let mut floor = draw("floor", &floor_mesh(&gpu, 3.0), Mat4::IDENTITY, None);
    floor.params.layers = Some(layered());
    floor.params.emissive = [0.125, 0.0, 0.0];
    let plate = draw(
        "caster",
        &floor_mesh(&gpu, 0.4),
        Mat4::from_translation(Vec3::new(1.0, 1.0, 0.0)),
        None,
    );
    let light = Light::directional(-Vec3::new(1.0, 1.0, 0.0).normalize(), Vec3::ONE, 1.0);
    let lights = LightList {
        lights: vec![light.with_shadow(ShadowSettings {
            resolution: 512,
            cascades: CascadeSettings {
                count: 1,
                max_distance: 15.0,
                ..Default::default()
            },
            ..Default::default()
        })],
    };
    let mut scene = [floor, plate];
    let shadow = render(&mut pipeline, &view, &scene, &lights)?
        .0
        .pixel(32, 32);
    assert_eq!(shadow, [0.125, 0.0, 0.0, 1.0]);
    scene[0].params.receive_shadows = false;
    let lit = render(&mut pipeline, &view, &scene, &lights)?
        .0
        .pixel(32, 32);
    assert!(lit[0] > shadow[0] + 0.05 && lit[1] > 0.05);
    Ok(gpu.check_errors()?)
}
