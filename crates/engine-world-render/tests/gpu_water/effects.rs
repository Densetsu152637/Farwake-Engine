//! GPU tests of the opt-in water effects: reflections, scattering, the level-of-detail ocean
//! and exclusion volumes.
use super::*;
use engine_project::world::water::WaterEffectsSet;
use engine_water::{ExclusionBox, LodGrid, WaterEffects};

pub(super) fn with_effects(mut world: World, effects: WaterEffects) -> World {
    let mut set = WaterEffectsSet::default();
    set.bodies.insert("lake".into(), Arc::new(effects));
    world.insert_resource(set);
    world
}

fn flat(half: f32) -> World {
    world_with(surface(lake(half), Waves::Flat, 0.0), half, 32)
}

fn differing(a: &[u8], b: &[u8]) -> usize {
    a.chunks(4)
        .zip(b.chunks(4))
        .filter(|(x, y)| x.iter().zip(y.iter()).any(|(p, q)| p.abs_diff(*q) > 2))
        .count()
}

/// A red wall standing in a flat lake is mirrored below its foot with reflections on; away
/// from it the trace misses and the water shows the environment as before.
#[test]
#[ignore = "requires a native GPU adapter"]
fn reflections_mirror_geometry_above_the_water() -> Result<()> {
    let mut r = Renderer::new()?;
    let wall = quad(
        &r.gpu,
        [
            Vec3::new(-4.0, 0.0, -8.0),
            Vec3::new(4.0, 0.0, -8.0),
            Vec3::new(4.0, 6.0, -8.0),
            Vec3::new(-4.0, 6.0, -8.0),
        ],
    )?;
    let meshes = [unlit("wall", &wall, [1.0, 0.0, 0.0, 1.0])];
    let v = view(Vec3::new(0.0, 2.5, 12.0), Vec3::new(0.0, 1.0, -8.0))?;
    let (plain, _) = r.render(&v, &meshes, Some(&flat(40.0)))?;
    let world = with_effects(
        flat(40.0),
        WaterEffects {
            reflections: true,
            ..Default::default()
        },
    );
    let (mirrored, _) = r.render(&v, &meshes, Some(&world))?;
    // The mirror image of the wall point (0, 2, -8) is seen at this water point.
    let t = 2.5 / (2.5 + 2.0);
    let at = Vec3::new(0.0, 2.5, 12.0).lerp(Vec3::new(0.0, -2.0, -8.0), t);
    let (x, y) = pixel_of(&v, at);
    let (before, after) = (pixel(&plain, x, y), pixel(&mirrored, x, y));
    eprintln!("mirror pixel {before:?} -> {after:?}");
    assert!(
        linear(after[0]) > linear(before[0]) + 0.02,
        "{before:?} {after:?}"
    );
    // Far to the side there is nothing to hit.
    let (x, y) = pixel_of(&v, Vec3::new(-9.0, 0.0, 0.0));
    let (before, after) = (pixel(&plain, x, y), pixel(&mirrored, x, y));
    assert!(before[0].abs_diff(after[0]) <= 2, "{before:?} {after:?}");
    Ok(())
}

/// With the sky lighting surfaces, a missed trace shows the sky's environment map instead of
/// the flat ambient sky.
#[test]
#[ignore = "requires a native GPU adapter"]
fn missed_reflections_show_the_environment_map() -> Result<()> {
    let mut r = Renderer::with_aerial()?;
    let v = view(Vec3::new(0.0, 3.0, 20.0), Vec3::new(0.0, 0.0, -10.0))?;
    let world = with_effects(
        flat(100.0),
        WaterEffects {
            reflections: true,
            ..Default::default()
        },
    );
    let controls = r.aerial.clone().expect("built with_aerial");
    let mut v = v;
    let settings = atmosphere::AtmosphereSettings::default();
    controls.set(
        v.id,
        Some(atmosphere::AtmosphereFrame::new(settings, ALTITUDE_ABOVE)?),
    )?;
    v.features.set(atmosphere::ATMOSPHERE_FEATURE, true);
    v.features
        .set(atmosphere::ATMOSPHERE_LIGHTING_FEATURE, true);
    let (plain, _) = r.render(&v, &[], Some(&flat(100.0)))?;
    let (mapped, _) = r.render(&v, &[], Some(&world))?;
    let changed = differing(&plain, &mapped);
    eprintln!("pixels showing the environment map: {changed}");
    assert!(changed > (SIZE[0] * SIZE[1]) as usize / 20, "{changed}");
    Ok(())
}

/// Scattering adds light that depends on the sun's direction, and deep water still absorbs
/// red: a light bottom 8 m down is darker than one 1.5 m down and lost more red than blue.
#[test]
#[ignore = "requires a native GPU adapter"]
fn scattering_follows_the_sun_direction() -> Result<()> {
    let mut r = Renderer::new()?;
    let v = view(Vec3::new(0.0, 8.0, 15.0), Vec3::new(0.0, 0.0, -5.0))?;
    let world = with_effects(
        flat(60.0),
        WaterEffects {
            scattering: 4.0,
            ..Default::default()
        },
    );
    let lights = |toward_viewer: f32| {
        let travel = Vec3::new(0.0, -1.0, toward_viewer).normalize();
        LightList {
            lights: vec![Light::directional(travel, Vec3::ONE, 1.0)],
        }
    };
    let (x, y) = pixel_of(&v, Vec3::new(3.0, 0.0, -5.0));
    let mut gain = Vec::new();
    // The sun ahead of the viewer, then behind: same elevation.
    for travel_z in [1.0, -1.0] {
        let (off, _) = r.render_with_lights(&v, &[], Some(&flat(60.0)), &lights(travel_z))?;
        let (on, _) = r.render_with_lights(&v, &[], Some(&world), &lights(travel_z))?;
        let (off, on) = (pixel(&off, x, y), pixel(&on, x, y));
        eprintln!("travel z {travel_z}: {off:?} -> {on:?}");
        assert!(linear(on[0]) <= linear(on[2]), "absorbed water stays blue");
        gain.push(luminance(on) - luminance(off));
    }
    assert!(gain[0] > 0.005, "{gain:?}");
    assert!(gain[0] > 1.5 * gain[1], "{gain:?}");
    // The same scattering water over a light bottom at two depths.
    let down = view(Vec3::new(0.0, 10.0, 3.0), Vec3::ZERO)?;
    let mut over = |depth: f32| -> Result<[u8; 4]> {
        let bottom = quad(
            &r.gpu,
            [
                Vec3::new(-30.0, -depth, 30.0),
                Vec3::new(30.0, -depth, 30.0),
                Vec3::new(30.0, -depth, -30.0),
                Vec3::new(-30.0, -depth, -30.0),
            ],
        )?;
        let meshes = [unlit("bottom", &bottom, [0.8, 0.8, 0.8, 1.0])];
        let (pixels, _) = r.render_with_lights(&down, &meshes, Some(&world), &lights(-1.0))?;
        Ok(pixel(&pixels, SIZE[0] / 2, SIZE[1] / 2))
    };
    let (shallow, deep) = (over(1.5)?, over(8.0)?);
    eprintln!("bottom 1.5 m {shallow:?}, 8 m {deep:?}");
    assert!(
        luminance(deep) < luminance(shallow) - 0.1,
        "{shallow:?} {deep:?}"
    );
    let lost = |c: usize| linear(shallow[c]) - linear(deep[c]);
    assert!(lost(0) > lost(2) + 0.1, "{shallow:?} {deep:?}");
    Ok(())
}

/// Refraction shifts opaque geometry below a tilted surface: the edge of a white floor on the
/// left half of the view appears further right than through the same water without it.
#[test]
#[ignore = "requires a native GPU adapter"]
fn refraction_shifts_geometry_below_the_surface() -> Result<()> {
    let mut r = Renderer::new()?;
    let v = view(Vec3::new(0.0, 15.0, 1.0), Vec3::ZERO)?;
    let floor = quad(
        &r.gpu,
        [
            Vec3::new(-30.0, -8.0, 30.0),
            Vec3::new(0.0, -8.0, 30.0),
            Vec3::new(0.0, -8.0, -30.0),
            Vec3::new(-30.0, -8.0, -30.0),
        ],
    )?;
    let meshes = [unlit("floor", &floor, [1.0, 1.0, 1.0, 1.0])];
    // Clear, foamless water tilted 20 degrees about Z.
    let tilted = |refraction: f32| {
        let mut water = surface(lake(12.0), Waves::Flat, 0.0);
        water.optics.absorption = [0.0; 3];
        water.optics.foam_intensity = 0.0;
        water.optics.refraction = refraction;
        let mut world = world_with(water, 12.0, 32);
        world.resource_mut::<WaterRenderSet>().items[0].world_from_local =
            Mat4::from_rotation_z(20f32.to_radians()).to_cols_array_2d();
        world
    };
    // The first dark column right of the floor in the middle row.
    let mut edge = |refraction: f32| -> Result<u32> {
        let (pixels, _) = r.render(&v, &meshes, Some(&tilted(refraction)))?;
        let row = SIZE[1] / 2;
        assert!(luminance(pixel(&pixels, SIZE[0] / 2 - 20, row)) > 0.3);
        Ok((SIZE[0] / 2 - 20..SIZE[0])
            .find(|&x| luminance(pixel(&pixels, x, row)) < 0.3)
            .unwrap_or(SIZE[0]))
    };
    let (straight, refracted) = (edge(0.0)?, edge(1.0)?);
    eprintln!("floor edge column {straight} -> {refracted}");
    assert!(straight.abs_diff(SIZE[0] / 2) <= 2, "{straight}");
    // Column offset: sin(20 degrees) * refraction * 0.05 of the width, about 3 pixels.
    assert!(
        (straight + 2..=straight + 4).contains(&refracted),
        "{straight} -> {refracted}"
    );
    Ok(())
}

fn shadow_receiver_and_light(gpu: &GpuContext) -> Result<(Arc<GpuMesh>, LightList)> {
    // A lit receiver: `quad` has no normals.
    let corner = |x: f32, z: f32| EngineVertex {
        position: [x, 0.0, z],
        uv: [0.0; 2],
        color: [1.0; 4],
        normal: Vec3::Y.to_array(),
    };
    let floor = GpuMesh::from_engine_vertices(
        &gpu.device,
        "exclusion shadow receiver",
        &[
            corner(-20.0, -20.0),
            corner(-20.0, 20.0),
            corner(20.0, 20.0),
            corner(20.0, -20.0),
        ],
        &[0, 1, 2, 0, 2, 3],
    )?;
    let light = LightList {
        lights: vec![
            Light::directional(Vec3::new(-1.0, -1.0, 0.0).normalize(), Vec3::ONE, 1.0)
                .with_shadow(ShadowSettings::default()),
        ],
    };
    Ok((floor, light))
}

/// The surface an exclusion volume removes casts no shadow: under it the floor is as lit as
/// without water, and beside it the water still shadows the floor.
#[test]
#[ignore = "requires a native GPU adapter"]
fn cast_shadows_leave_no_shadow_inside_an_exclusion_volume() -> Result<()> {
    let mut r = Renderer::new()?;
    let (floor, light) = shadow_receiver_and_light(&r.gpu)?;
    let meshes = [SceneMesh {
        params: MaterialParams::default(),
        ..unlit("floor", &floor, [1.0; 4])
    }];
    // Looking from the side the light comes from the other way, past the lake's edge.
    let v = view(Vec3::new(-20.0, 20.0, 0.0), Vec3::new(-5.0, 0.0, 0.0))?;
    // A flat lake 5 m up, without water on its -Z half.
    let mut world = with_effects(
        world_with(surface(lake(4.0), Waves::Flat, 0.0), 4.0, 64),
        WaterEffects {
            exclusions: vec![ExclusionBox {
                box_from_water: Mat4::from_translation(Vec3::new(0.0, 0.0, 4.0)),
                half_extent: Vec3::new(5.0, 1.0, 4.0),
            }],
            ..Default::default()
        },
    );
    {
        let mut set = world.resource_mut::<WaterRenderSet>();
        set.items[0].world_from_local =
            Mat4::from_translation(Vec3::new(0.0, 5.0, 0.0)).to_cols_array_2d();
        set.items[0].cast_shadows = true;
    }
    let (bare, _) = r.render_with_lights(&v, &meshes, None, &light)?;
    let (cast, _) = r.render_with_lights(&v, &meshes, Some(&world), &light)?;
    for x in [-7.0, -5.0, -3.0] {
        let lit = |pixels: &[u8], z: f32| {
            let (column, row) = pixel_of(&v, Vec3::new(x, 0.0, z));
            luminance(pixel(pixels, column, row))
        };
        let (dry, wet) = (lit(&bare, -2.0), lit(&cast, -2.0));
        assert!(dry > 0.02 && (dry - wet).abs() < 0.01, "x {x}: {dry} {wet}");
        let (dry, wet) = (lit(&bare, 2.0), lit(&cast, 2.0));
        assert!(
            wet < dry * 0.8,
            "no shadow beside the volume, x {x}: {dry} {wet}"
        );
    }
    Ok(())
}

fn ocean_with_shadow_openings(camera_x: &[f32]) -> World {
    let shape = WaterShape::Ocean {
        half_extent: Vec2::splat(20.0),
    };
    let mut world = world_with(surface(shape, Waves::Flat, 0.0), 20.0, 32);
    {
        let mut set = world.resource_mut::<WaterRenderSet>();
        set.items[0].kind = WaterKind::Ocean;
        set.items[0].world_from_local = Mat4::from_translation(Vec3::Y * 5.0).to_cols_array_2d();
    }
    let effects = WaterEffects {
        lod: Some(LodGrid {
            near_extent: 32.0,
            reach: 5000.0,
        }),
        // A fixed opening at each station ends 5 m to the right of the camera.
        exclusions: camera_x
            .iter()
            .map(|&x| ExclusionBox {
                box_from_water: Mat4::from_translation(Vec3::new(5.0 - x, 0.0, 0.0)),
                half_extent: Vec3::new(10.0, 1.0, 20.0),
            })
            .collect(),
        ..Default::default()
    };
    with_effects(world, effects)
}

/// View both floor samples through a dry opening. At 45 degrees the light rays cross the
/// ocean 5 m farther right, on opposite sides of the opening's visible edge.
#[test]
#[ignore = "requires a native GPU adapter"]
fn level_of_detail_ocean_shadows_follow_the_visible_surface() -> Result<()> {
    let mut r = Renderer::new()?;
    let (floor, light) = shadow_receiver_and_light(&r.gpu)?;
    let stations = [0.0, 700.0];
    let mut world = ocean_with_shadow_openings(&stations);
    for x in stations {
        let v = view(Vec3::new(x, 20.0, 0.0), Vec3::new(x, 0.0, -10.0))?;
        let meshes = [SceneMesh {
            world_from_local: Mat4::from_translation(Vec3::X * x),
            params: MaterialParams::default(),
            ..unlit("floor", &floor, [1.0; 4])
        }];
        let sample = |pixels: &[u8], dx: f32, y: f32| {
            let (column, row) = pixel_of(&v, Vec3::new(x + dx, y, -10.0));
            pixel(pixels, column, row)
        };
        world.resource_mut::<WaterRenderSet>().items[0].cast_shadows = false;
        let (ocean, _) = r.render(&v, &[], Some(&world))?;
        assert!(!covered(sample(&ocean, 3.0, 5.0)), "opening at x {x}");
        assert!(covered(sample(&ocean, 7.0, 5.0)), "ocean at x {x}");
        let (lit, _) = r.render_with_lights(&v, &meshes, Some(&world), &light)?;
        world.resource_mut::<WaterRenderSet>().items[0].cast_shadows = true;
        let (cast, _) = r.render_with_lights(&v, &meshes, Some(&world), &light)?;
        let floor_light = |pixels: &[u8], dx| luminance(sample(pixels, dx, 0.0));
        let (dry, wet) = (floor_light(&lit, -2.0), floor_light(&lit, 2.0));
        assert!(
            dry > 0.02 && wet > 0.02,
            "unlit floor at x {x}: {dry} {wet}"
        );
        let through = floor_light(&cast, -2.0);
        let shadow = floor_light(&cast, 2.0);
        assert!(
            (through - dry).abs() < 0.01,
            "opening at x {x}: {dry} {through}"
        );
        assert!(
            shadow < wet * 0.8,
            "missing ocean shadow at x {x}: {wet} {shadow}"
        );
    }
    Ok(())
}

/// The camera-centred ocean follows the camera and meets the horizon; the authored grid does
/// not.
#[test]
#[ignore = "requires a native GPU adapter"]
fn level_of_detail_ocean_reaches_the_horizon_as_the_camera_moves() -> Result<()> {
    let mut r = Renderer::new()?;
    let effects = WaterEffects {
        lod: Some(LodGrid {
            near_extent: 32.0,
            reach: 5000.0,
        }),
        ..Default::default()
    };
    let world = with_effects(flat(20.0), effects);
    for x in [0.0, 700.0, -2500.0] {
        let eye = Vec3::new(x, 10.0, 0.0);
        let v = view(eye, eye + Vec3::new(0.0, 0.0, -100.0))?;
        let (pixels, _) = r.render(&v, &[], Some(&world))?;
        // A level camera: the horizon is the middle row, the water fills the rows below.
        for column in [2, SIZE[0] / 2, SIZE[0] - 3] {
            for row in [SIZE[1] / 2 + 2, SIZE[1] - 2] {
                assert!(
                    covered(pixel(&pixels, column, row)),
                    "camera x {x}: hole at ({column}, {row})"
                );
            }
            assert!(!covered(pixel(&pixels, column, 1)));
        }
        // No cracks anywhere below the horizon.
        let holes = (SIZE[1] / 2 + 2..SIZE[1])
            .flat_map(|row| (0..SIZE[0]).map(move |column| (column, row)))
            .filter(|&(column, row)| !covered(pixel(&pixels, column, row)))
            .count();
        assert_eq!(holes, 0, "camera x {x}");
    }
    Ok(())
}

/// No surface is drawn inside an exclusion volume, whether it is fixed (a cave) or has moved
/// with a hull, and the camera inside one under water sees no underwater fog.
#[test]
#[ignore = "requires a native GPU adapter"]
fn exclusion_volumes_cut_the_surface_and_the_underwater_fog() -> Result<()> {
    let mut r = Renderer::new()?;
    let v = view(Vec3::new(0.0, 12.0, 18.0), Vec3::ZERO)?;
    let volume = |center: Vec3| WaterEffects {
        exclusions: vec![ExclusionBox {
            box_from_water: Mat4::from_translation(-center),
            half_extent: Vec3::new(3.0, 2.0, 3.0),
        }],
        ..Default::default()
    };
    // The hull's volume at two successive places.
    for center in [Vec3::ZERO, Vec3::new(7.0, 0.0, 0.0)] {
        let world = with_effects(flat(30.0), volume(center));
        let (pixels, _) = r.render(&v, &[], Some(&world))?;
        let (x, y) = pixel_of(&v, center);
        assert!(!covered(pixel(&pixels, x, y)), "water inside {center}");
        let (x, y) = pixel_of(&v, center + Vec3::new(-6.0, 0.0, 0.0));
        assert!(covered(pixel(&pixels, x, y)), "no water beside {center}");
    }
    // A cave 6 m under the surface: inside it a wall 2 m away is not fogged.
    let wall = quad(
        &r.gpu,
        [
            Vec3::new(-3.0, -9.0, -2.0),
            Vec3::new(3.0, -9.0, -2.0),
            Vec3::new(3.0, -3.0, -2.0),
            Vec3::new(-3.0, -3.0, -2.0),
        ],
    )?;
    let meshes = [unlit("wall", &wall, [1.0, 1.0, 1.0, 1.0])];
    let inside = view(Vec3::new(0.0, -6.0, 0.0), Vec3::new(0.0, -6.0, -2.0))?;
    let world = with_effects(flat(30.0), volume(Vec3::new(0.0, -6.0, 0.0)));
    let (dry, _) = r.render(&inside, &meshes, Some(&world))?;
    assert_eq!(r.status.get().underwater, None);
    let (wet, _) = r.render(&inside, &meshes, Some(&flat(30.0)))?;
    let (bare, _) = r.render(&inside, &meshes, None)?;
    let (x, y) = (SIZE[0] / 2, SIZE[1] / 2);
    assert_ne!(pixel(&wet, x, y), pixel(&bare, x, y));
    for c in 0..3 {
        assert!(pixel(&dry, x, y)[c].abs_diff(pixel(&bare, x, y)[c]) <= 2);
    }
    Ok(())
}

/// Effects that are all off leave the image as without any.
#[test]
#[ignore = "requires a native GPU adapter"]
fn water_with_effects_off_renders_as_before() -> Result<()> {
    let mut r = Renderer::new()?;
    let v = view(Vec3::new(0.0, 12.0, 30.0), Vec3::new(0.0, 0.0, -5.0))?;
    let base = || world_with(surface(lake(30.0), gerstner(), 0.7), 30.0, 64);
    let (a, _) = r.render(&v, &[], Some(&base()))?;
    let (b, _) = r.render(
        &v,
        &[],
        Some(&with_effects(base(), WaterEffects::default())),
    )?;
    assert_eq!(differing(&a, &b), 0);
    Ok(())
}
