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
/// red.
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
