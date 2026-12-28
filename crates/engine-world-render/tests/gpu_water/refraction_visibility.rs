//! Adjacent filter taps, open holes in a water surface and far-plane depth.
use super::*;
use engine_water::LodGrid;

#[test]
#[ignore = "requires a native GPU adapter"]
fn the_second_bilinear_tap_cannot_import_a_foreground_post() -> Result<()> {
    let mut r = Renderer::new()?;
    let camera = Mat4::from_translation(15.0 * Vec3::Y)
        * Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    let projection = glam::camera::rh::proj::directx::perspective(0.9, 4.0 / 3.0, 0.1, 100.0);
    let perspective = ViewData::new(ViewId::MAIN, camera, projection, SIZE, SIZE)?;
    let water = tilted(1.0);
    for (v, parallel) in [(overhead()?, true), (perspective, false)] {
        for y in [1.0, -3.0] {
            let metres = if parallel {
                0.125
            } else {
                (15.0 - y) * 0.45f32.tan() / 60.0
            };
            let mut post = pane(&r.gpu, y)?;
            post.params.transparent = false;
            post.params.tint[3] = 1.0;
            // Column 80 samples 77.264. Only 78 has any red.
            post.world_from_local = Mat4::from_translation(-1.5 * metres * Vec3::X)
                * Mat4::from_scale(Vec3::new(0.1 * metres, 1.0, 1.0));
            let scene = [post];
            let dry = frame(&mut r, &v, &scene, None)?;
            red(&dry, 77, 0.0);
            red(&dry, 78, 1.0);
            red(&dry, 79, 0.0);
            let wet = frame(&mut r, &v, &scene, Some(&water))?;
            if y > 0.0 {
                red(&wet, 78, 1.0);
                red(&wet, 80, 0.0);
            } else {
                red(&wet, 80, 0.98 * 0.264);
            }
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn an_open_hull_blocks_water_fog_only_along_its_dry_rays() -> Result<()> {
    let mut r = Renderer::new()?;
    let base = surface(lake(40.0), Waves::Flat, 0.0);
    for x in [0.0, 6.0] {
        let centre = Vec3::X * x;
        let eye = centre - Vec3::Y;
        let wet = effects::with_effects(
            world_with(base.clone(), 40.0, 32),
            WaterEffects {
                exclusions: vec![ExclusionBox {
                    box_from_water: Mat4::from_translation(-centre),
                    half_extent: Vec3::new(2.0, 2.0, 2.0),
                }],
                ..Default::default()
            },
        );
        let up = view(eye, centre + Vec3::new(0.0, 3.0, -0.1))?;
        let roof = quad(
            &r.gpu,
            [
                Vec3::new(x - 4.0, 4.0, -3.0),
                Vec3::new(x + 4.0, 4.0, -3.0),
                Vec3::new(x + 4.0, 4.0, 3.0),
                Vec3::new(x - 4.0, 4.0, 3.0),
            ],
        )?;
        let scene = [unlit("roof", &roof, [1.0; 4])];
        for meshes in [&scene[..], &[][..]] {
            let clear = frame(&mut r, &up, meshes, None)?;
            let through = frame(&mut r, &up, meshes, Some(&wet))?;
            assert_eq!(r.status.get().underwater, None);
            for c in 0..3 {
                let a = clear.pixel(80, ROW)[c];
                let b = through.pixel(80, ROW)[c];
                assert!((a - b).abs() < 0.002, "x={x} channel {c}: {a} vs {b}");
            }
        }
        let side = view(eye, eye - Vec3::Z)?;
        let wall = quad(
            &r.gpu,
            [
                Vec3::new(x - 3.0, -6.0, -15.0),
                Vec3::new(x + 3.0, -6.0, -15.0),
                Vec3::new(x + 3.0, 0.0, -15.0),
                Vec3::new(x - 3.0, 0.0, -15.0),
            ],
        )?;
        let scene = [unlit("wall", &wall, [1.0; 4])];
        red(&frame(&mut r, &side, &scene, None)?, 80, 1.0);
        let beyond = frame(&mut r, &side, &scene, Some(&wet))?;
        assert!(beyond.pixel(80, ROW)[0] < 0.7);
    }
    Ok(())
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn far_ocean_does_not_pull_the_horizon_ahead_of_visible_markers() -> Result<()> {
    let mut r = Renderer::new()?;
    let water = effects::with_effects(
        world_with(surface(lake(30.0), Waves::Flat, 0.0), 30.0, 128),
        WaterEffects {
            lod: Some(LodGrid {
                near_extent: 64.0,
                reach: 30_000.0,
            }),
            ..Default::default()
        },
    );
    // Row 60 reaches the water at ~12 km, past the 10 km far plane.
    let camera = Mat4::from_translation(Vec3::Y * 55.0);
    let clip = glam::camera::rh::proj::directx::perspective(1.0, 4.0 / 3.0, 0.1, 10_000.0);
    let mut v = ViewData::new(ViewId::MAIN, camera, clip, SIZE, SIZE)?;
    v.ambient = Vec3::splat(0.1);
    let corners = [
        Vec3::new(-600.0, -400.0, -9500.0),
        Vec3::new(600.0, -400.0, -9500.0),
        Vec3::new(600.0, 400.0, -9500.0),
        Vec3::new(-600.0, 400.0, -9500.0),
    ];
    let mesh = quad(&r.gpu, corners)?;
    let mut solid = unlit("solid", &mesh, [1.0, 0.0, 0.0, 1.0]);
    solid.world_from_local = Mat4::from_translation(-1300.0 * Vec3::X);
    let mut pane = unlit("pane", &mesh, [0.0, 1.0, 0.0, 1.0]);
    pane.world_from_local = Mat4::from_translation(1300.0 * Vec3::X);
    pane.params.transparent = true;
    let scene = [solid, pane];
    let dry = frame(&mut r, &v, &scene, None)?;
    let wet = frame(&mut r, &v, &scene, Some(&water))?;
    for (x, c) in [(65, 0), (95, 1)] {
        assert!(dry.pixel(x, ROW)[c] > 0.99);
        assert_eq!(wet.pixel(x, ROW), dry.pixel(x, ROW));
    }
    for x in 75..86 {
        assert!(wet.pixel(x, ROW)[2] > 0.01, "horizon gap at {x}");
    }
    Ok(())
}
