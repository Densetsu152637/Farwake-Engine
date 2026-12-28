//! Regressions at a water exit and the finite boundary of a wave-bearing ribbon.
use super::*;

fn fog_billboards() -> Vec<ParticleEmitter> {
    let mut emitters = Vec::new();
    for z in [-1.0, 1.0] {
        for (x, red, blend) in [
            (-2.0, 0.0, ParticleBlend::Additive),
            (0.0, 1.0, ParticleBlend::Additive),
            (2.0, 0.0, ParticleBlend::Alpha),
        ] {
            let color = Vec4::new(red, 0.0, 0.0, 0.5);
            emitters.push(ParticleEmitter {
                id: format!("fog-{x}-{z}"),
                capacity: 4,
                spawn_rate: 4.0,
                position: Vec3::new(x, 4.0, z),
                lifetime: [100.0; 2],
                speed: [0.0; 2],
                gravity: Vec3::ZERO,
                size: [0.65; 2],
                start_color: color,
                end_color: color,
                // One row uses the plain pipeline, the other the soft, shaded pipeline.
                soft_distance: if z > 0.0 { 0.1 } else { 0.0 },
                blend,
                ..Default::default()
            });
        }
    }
    emitters
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn additive_billboards_at_an_exit_attenuate_emission_without_adding_air_glow() -> Result<()> {
    let (mut r, controls) = renderer_with_fog()?;
    let mut v = looking_up()?;
    v.ambient = Vec3::splat(0.6);
    v.features.set(FOG_FEATURE, true);
    let wet = pond(vec![]);
    let fog = FogFrame::new(thick_air(), v.camera_position().as_dvec3().to_array(), 0.0)?;
    controls.set_submerged(v.id, fog, Vec::new())?;
    let black = |height| -> Result<_> {
        let mut draw = ceiling(&r.gpu, height, false)?;
        draw.params.tint = [0.0, 0.0, 0.0, 1.0];
        Ok([draw])
    };
    let far = black(9.0)?;
    let near = black(4.0)?;
    let background = frame(&mut r, &v, &far, Some(&wet))?;
    let opaque = frame(&mut r, &v, &near, Some(&wet))?;
    r.pipeline.advance_particles(
        ParticleTick {
            id: 1,
            dt: 0.25,
            origin: [0.0; 3],
        },
        &fog_billboards(),
    )?;
    let result = frame(&mut r, &v, &far, Some(&wet))?;
    for z in [-1.0, 1.0] {
        for x in [-2.0, 0.0, 2.0] {
            let (i, j) = pixel_of(&v, Vec3::new(x, 4.0, z));
            let back = background.pixel(i, j)[0];
            let haze = opaque.pixel(i, j)[0];
            assert!(haze > 0.01 && back > haze + 0.01, "{haze} vs {back}");
            let expected = if x < 0.0 {
                back
            } else if x == 0.0 {
                back + 0.5 * (-0.2f32 - 0.08 * 4.0).exp()
            } else {
                0.5 * (back + haze)
            };
            let actual = result.pixel(i, j)[0];
            assert!(
                (actual - expected).abs() < 0.004,
                "({x},{z}) {actual} vs {expected}"
            );
        }
    }
    Ok(())
}

fn ribbon(points: [[f32; 3]; 2], waves: Waves) -> World {
    let river = RiverSpline::new(&RiverSettings {
        points: points.to_vec(),
        widths: vec![12.0],
        subdivisions: 64,
        ..Default::default()
    })
    .unwrap();
    river_world(river, waves, 256)
}

fn river_world(river: RiverSpline, waves: Waves, grid: u32) -> World {
    let surface = medium(WaterShape::River(Arc::new(river)), waves);
    let mut world = world_with(surface, 40.0, grid);
    world.resource_mut::<WaterRenderSet>().items[0].kind = WaterKind::River;
    world
}

fn choppy(wavelength: f32, amplitude: f32, steepness: f32) -> Waves {
    let set = GerstnerSet::deep(&[GerstnerWave {
        wavelength,
        amplitude,
        steepness,
        direction_degrees: 0.0,
        phase: 0.0,
    }])
    .unwrap();
    Waves::Gerstner(Arc::new(set))
}

const STRAIGHT: [[f32; 3]; 2] = [[0.0, 0.0, -12.0], [0.0, 0.0, 12.0]];

#[test]
#[ignore = "requires a native GPU adapter"]
fn river_waves_keep_both_banks_and_the_camera_inside_the_finite_ribbon() -> Result<()> {
    let mut r = Renderer::new()?;
    let wet = ribbon(STRAIGHT, choppy(6.0, 0.2, 0.5));
    let set = wet.resource::<WaterRenderSet>();
    let v = overhead()?;
    let mut floor = pane(&r.gpu, -4.0)?;
    floor.params.transparent = false;
    floor.params.tint = [1.0; 4];
    floor.world_from_local = Mat4::from_scale(Vec3::new(3.0, 1.0, 3.0));
    let image = frame(&mut r, &v, &[floor], Some(&wet))?;
    for (x, inside) in [(-6.2, false), (-5.8, true), (5.8, true), (6.2, false)] {
        let p = Vec3::new(x, -1.0, 0.0);
        assert_eq!(water::camera_underwater(set, p).is_some(), inside);
        let (i, j) = pixel_of(&v, p);
        let red = image.pixel(i, j)[0];
        assert_eq!(red < 0.7, inside, "bank x={x}, red={red}");
    }
    for z in [-20.0, 20.0] {
        let eye = Vec3::new(0.0, -1.0, z);
        assert!(water::camera_underwater(set, eye).is_none());
        frame(&mut r, &view(eye, eye - Vec3::Z)?, &[], Some(&wet))?;
        assert!(r.status.get().underwater.is_none());
    }
    Ok(())
}

// Centre pixel (80, 60) is 1/16 m right and down from an orthographic camera.
fn ray_at(x: f32, y: f32) -> Result<ViewData> {
    let camera = Mat4::from_translation(Vec3::new(x - 0.0625, y, 0.0625))
        * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
    let clip = glam::camera::rh::proj::directx::orthographic(-10.0, 10.0, -7.5, 7.5, 0.01, 50.0);
    Ok(ViewData::new(ViewId::MAIN, camera, clip, SIZE, SIZE)?)
}

fn check_river_exit(wet: &World, x: f32, eye_y: f32) -> Result<f32> {
    let set = wet.resource::<WaterRenderSet>();
    let sample = set.items[0]
        .surface
        .sample(Vec2::new(x, 0.0), &engine_water::NoGround)
        .unwrap();
    let mut r = Renderer::new()?;
    let v = ray_at(x, eye_y)?;
    let roof = ceiling(&r.gpu, 5.0, false)?;
    let image = frame(&mut r, &v, &[roof], Some(wet))?;
    assert_eq!(r.status.get().underwater.as_deref(), Some("lake"));
    expect_red(&image, (-0.2 * (sample.height - eye_y)).exp());
    Ok(sample.height)
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn river_base_height_uses_the_final_position_on_a_sloped_channel() -> Result<()> {
    // At rest x=0 this wave displaces one metre along +X, with zero wave height.
    // At x=1 the channel itself is already half a metre above the origin.
    let wet = ribbon(
        [[-4.0, -2.0, 0.0], [4.0, 2.0, 0.0]],
        choppy(8.0, 0.5, std::f32::consts::FRAC_PI_4),
    );
    let height = check_river_exit(&wet, 1.0, 0.25)?;
    assert!((height - 0.5).abs() < 0.001, "height={height}");
    Ok(())
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn fft_river_exit_matches_the_inverted_wave_at_a_ribbon_vertex() -> Result<()> {
    let ocean = OceanSpectrum::new(
        &OceanSettings {
            resolution: 32,
            patch_length: 32.0,
            choppiness: 1.5,
            ..Default::default()
        },
        GRAVITY,
    )?;
    let wet = ribbon(STRAIGHT, Waves::Ocean(Arc::new(ocean.frame(0.0)?)));
    check_river_exit(&wet, 0.0, -2.0)?;

    // Two quads along and across. Every vertex, including the centre, is a
    // whole FFT period from its neighbours. Forward displacement translates
    // this entire sheet at the raw height, so interpolation cannot hide it.
    let period = ocean.settings().patch_length;
    let river = RiverSpline::new(&RiverSettings {
        points: vec![[0.0, 0.0, -period], [0.0, 0.0, period]],
        widths: vec![2.0 * period],
        subdivisions: 2,
        ..Default::default()
    })?;
    // Pick by CPU physics alone. For heights within a metre of zero the
    // slope of exp(-0.2 * (h + 2)) has magnitude >= 0.109. A 12.5 cm gap
    // therefore moves red by more than three times the 0.004 tolerance.
    for seed in 2..=65 {
        let settings = OceanSettings {
            seed,
            amplitude: 4.0,
            ..ocean.settings().clone()
        };
        let frame = OceanSpectrum::new(&settings, GRAVITY)?.frame(0.0)?;
        let (wave, inverse) = frame.sample(Vec2::ZERO);
        let height = wave.offset.y;
        let raw = frame.at_rest(Vec2::ZERO).offset.y;
        if inverse.converged
            && wave.determinant > 0.5
            && (0.125..=1.0).contains(&height.abs())
            && raw.abs() <= 1.0
            && (height - raw).abs() >= 0.125
        {
            eprintln!("FFT seed={seed}, inverted height={height}, raw height={raw}");
            let wet = river_world(river, Waves::Ocean(Arc::new(frame)), 16);
            check_river_exit(&wet, 0.0, -2.0)?;
            return Ok(());
        }
    }
    panic!("no converged FFT sample separated the inverted height from raw and flat water")
}
