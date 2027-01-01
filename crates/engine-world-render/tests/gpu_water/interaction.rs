//! GPU readback of ripples, wakes, deformers and foam on the rendered water.
use super::effects::with_effects;
use super::*;
use engine_water::{
    Deformer, DeformerShape, DeformerTexture, FoamSource, InteractionField, InteractionSettings,
    WaterEffects,
};

fn settings() -> InteractionSettings {
    InteractionSettings {
        enabled: true,
        size: [32.0, 32.0],
        resolution: 64,
        ..InteractionSettings::default()
    }
}

fn scene(field: Option<InteractionField>) -> World {
    let world = world_with(surface(lake(20.0), Waves::Flat, 0.0), 20.0, 128);
    with_effects(
        world,
        WaterEffects {
            interaction: field.map(|f| f.frame()),
            ..Default::default()
        },
    )
}

fn top() -> Result<ViewData> {
    view(Vec3::new(0.0, 22.0, 12.0), Vec3::ZERO)
}

fn pixel_pairs_near<'a>(
    v: &ViewData,
    a: &'a [u8],
    b: &'a [u8],
    x: f32,
    z: f32,
) -> impl Iterator<Item = ([u8; 4], [u8; 4])> + 'a {
    let (px, py) = pixel_of(v, Vec3::new(x, 0.0, z));
    (py.saturating_sub(12)..(py + 12).min(SIZE[1]))
        .flat_map(move |y| (px.saturating_sub(12)..(px + 12).min(SIZE[0])).map(move |x| (x, y)))
        .map(move |(x, y)| (pixel(a, x, y), pixel(b, x, y)))
}

/// Pixels within 12 around the water point `(x, z)` that differ between the images.
fn changed_near(v: &ViewData, a: &[u8], b: &[u8], x: f32, z: f32) -> usize {
    pixel_pairs_near(v, a, b, x, z)
        .filter(|&(p, q)| p.iter().zip(q).any(|(p, q)| p.abs_diff(q) > 2))
        .count()
}

/// Renders over a light bottom 2.5 m down, so a change of the surface height changes the
/// absorption seen through it.
fn render(r: &mut Renderer, field: Option<InteractionField>) -> Result<Vec<u8>> {
    let bottom = quad(
        &r.gpu,
        [
            Vec3::new(-20.0, -2.5, 20.0),
            Vec3::new(20.0, -2.5, 20.0),
            Vec3::new(20.0, -2.5, -20.0),
            Vec3::new(-20.0, -2.5, -20.0),
        ],
    )?;
    let meshes = [unlit("bottom", &bottom, [0.6, 0.6, 0.6, 1.0])];
    Ok(r.render(&top()?, &meshes, Some(&scene(field)))?.0)
}

fn field(settings: InteractionSettings) -> InteractionField {
    InteractionField::new(settings).unwrap()
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn camera_medium_follows_the_rendered_crest_and_trough() -> Result<()> {
    let mut r = Renderer::new()?;
    let v = view(Vec3::ZERO, -Vec3::Z)?;
    let wall = quad(
        &r.gpu,
        [
            Vec3::new(-3.0, -2.0, -5.0),
            Vec3::new(3.0, -2.0, -5.0),
            Vec3::new(3.0, 2.0, -5.0),
            Vec3::new(-3.0, 2.0, -5.0),
        ],
    )?;
    let meshes = [unlit("wall", &wall, [1.0; 4])];
    for (amplitude, immersed) in [(1.0, true), (-1.0, false)] {
        let world = scene(Some(field(InteractionSettings {
            deformers: vec![Deformer {
                amplitude,
                half_extent: [12.0; 2],
                ..Default::default()
            }],
            ..settings()
        })));
        let (pixels, _) = r.render(&v, &meshes, Some(&world))?;
        let red = pixel(&pixels, 80, 60)[0];
        assert_eq!(r.status.get().underwater.is_some(), immersed);
        if immersed {
            assert!(red < 225, "crest red {red}");
        } else {
            assert!(red >= 250, "trough red {red}");
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn an_excluded_upper_lake_cannot_hide_a_lower_wet_body() -> Result<()> {
    let mut r = Renderer::new()?;
    let mut world = world_with(surface(lake(20.0), Waves::Flat, 0.0), 20.0, 32);
    let mut lower = world.resource::<WaterRenderSet>().items[0].clone();
    lower.id = "lower".to_owned();
    lower.world_from_local = Mat4::from_translation(-Vec3::Y).to_cols_array_2d();
    world.resource_mut::<WaterRenderSet>().items.push(lower);
    let world = with_effects(
        world,
        WaterEffects {
            exclusions: vec![engine_water::ExclusionBox {
                box_from_water: Mat4::IDENTITY,
                half_extent: Vec3::splat(4.0),
            }],
            ..Default::default()
        },
    );
    let eye = -2.0 * Vec3::Y;
    r.render(&view(eye, eye - Vec3::Z)?, &[], Some(&world))?;
    assert_eq!(r.status.get().underwater.as_deref(), Some("lower"));
    Ok(())
}

/// A calm interaction grid renders like a body without one; ripples and a wake show.
#[test]
#[ignore = "requires a native GPU adapter"]
fn ripples_and_wakes_show_on_the_rendered_water() -> Result<()> {
    let mut r = Renderer::new()?;
    let v = top()?;
    let off = render(&mut r, None)?;
    let off_uploads = r.status.get().uploads;
    let calm = render(&mut r, Some(field(settings())))?;
    let calm_uploads = r.status.get().uploads;
    assert_eq!(changed_near(&v, &off, &calm, 0.0, 0.0), 0);
    let mut ripples = field(settings());
    ripples.disturb(Vec2::new(-6.0, 0.0), 2.0, 0.8);
    for _ in 0..20 {
        ripples.step(1.0 / 30.0, |_| 0.0);
    }
    let rippled = render(&mut r, Some(ripples))?;
    let ripple_uploads = r.status.get().uploads;
    assert!(changed_near(&v, &calm, &rippled, -6.0, 0.0) > 20);
    let mut wake = field(settings());
    for i in 0..60 {
        let at = Vec2::new(-8.0 + i as f32 * 0.2, 4.0);
        wake.move_body(at, Vec2::new(6.0, 0.0), 1.0, 1.0 / 30.0);
        wake.step(1.0 / 30.0, |_| 0.0);
    }
    let height = wake.sample(Vec2::new(0.0, 4.0)).height;
    let peak = (-4..=4)
        .flat_map(|x| (4..=12).map(move |z| Vec2::new(x as f32, z as f32) * 0.5))
        .map(|p| wake.sample(p).height.abs())
        .fold(0.0, f32::max);
    let waked = render(&mut r, Some(wake))?;
    let wake_uploads = r.status.get().uploads;
    let changed = changed_near(&v, &calm, &waked, 0.0, 4.0);
    let max_delta = pixel_pairs_near(&v, &calm, &waked, 0.0, 4.0)
        .flat_map(|(p, q)| p.into_iter().zip(q))
        .map(|(p, q)| p.abs_diff(q))
        .max()
        .unwrap();
    assert!(
        changed > 20,
        "wake at (0,4): {changed} changed pixels, max byte delta {max_delta}, height {height} m, \
         peak within ±2 m {peak} m, uploads off/calm/ripple/wake \
         {off_uploads}/{calm_uploads}/{ripple_uploads}/{wake_uploads}"
    );
    Ok(())
}

/// Shape and texture deformers show where they are and nowhere else.
#[test]
#[ignore = "requires a native GPU adapter"]
fn shape_and_texture_deformers_show_on_the_rendered_water() -> Result<()> {
    let mut r = Renderer::new()?;
    let v = top()?;
    let calm = render(&mut r, Some(field(settings())))?;
    let shape = Deformer {
        center: [-6.0, 0.0],
        half_extent: [3.0, 3.0],
        amplitude: 1.0,
        shape: DeformerShape::Bump,
        ..Deformer::default()
    };
    let texture = Deformer {
        center: [6.0, 0.0],
        half_extent: [3.0, 3.0],
        amplitude: 1.0,
        texture: Some(DeformerTexture {
            width: 2,
            height: 1,
            values: vec![1.0, -1.0],
        }),
        ..Deformer::default()
    };
    for (deformer, x, other) in [(shape, -6.0, 6.0), (texture, 6.0, -6.0)] {
        let shown = render(
            &mut r,
            Some(field(InteractionSettings {
                deformers: vec![deformer],
                ..settings()
            })),
        )?;
        assert!(changed_near(&v, &calm, &shown, x, 0.0) > 20, "at {x}");
        assert_eq!(changed_near(&v, &calm, &shown, other, 0.0), 0, "at {other}");
    }
    Ok(())
}

/// Surface foam and deep foam show, differ from each other, persist and decay.
#[test]
#[ignore = "requires a native GPU adapter"]
fn surface_and_deep_foam_show_persist_and_decay() -> Result<()> {
    let mut r = Renderer::new()?;
    let v = top()?;
    let (x, y) = pixel_of(&v, Vec3::ZERO);
    let foamed = |deep: f32, seconds_after: f32| {
        let mut f = field(InteractionSettings {
            foam_sources: vec![FoamSource {
                radius: 5.0,
                rate: 3.0,
                deep,
                ..FoamSource::default()
            }],
            foam_seconds: 2.0,
            deep_foam_seconds: 2.0,
            ..settings()
        });
        for _ in 0..30 {
            f.step(1.0 / 30.0, |_| 0.0);
        }
        f.stop_sources();
        for _ in 0..(seconds_after * 30.0) as u32 {
            f.step(1.0 / 30.0, |_| 0.0);
        }
        f
    };
    let clear = luminance(pixel(&render(&mut r, Some(field(settings())))?, x, y));
    let mut at = |deep: f32, after: f32| -> Result<f32> {
        Ok(luminance(pixel(
            &render(&mut r, Some(foamed(deep, after)))?,
            x,
            y,
        )))
    };
    let (surface_fresh, surface_later) = (at(0.0, 0.0)?, at(0.0, 3.0)?);
    let (deep_fresh, deep_later) = (at(1.0, 0.0)?, at(1.0, 3.0)?);
    eprintln!(
        "clear {clear}, surface {surface_fresh} {surface_later}, deep {deep_fresh} {deep_later}"
    );
    assert!(surface_fresh > clear + 0.1);
    assert!(surface_later > clear && surface_later < surface_fresh);
    assert!(deep_fresh > clear + 0.03);
    assert!(
        deep_fresh < surface_fresh,
        "deep foam is dimmed by the water above it"
    );
    assert!(deep_later > clear && deep_later < deep_fresh);
    Ok(())
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn deep_foam_requires_an_unobstructed_water_path() -> Result<()> {
    let mut r = Renderer::new()?;
    let mut body = surface(lake(20.0), Waves::Flat, 0.0);
    body.shoreline.foam_depth = 0.01;
    body.optics.foam_intensity = 1.0;
    body.optics.absorption = [0.0; 3];
    let mut foam = field(InteractionSettings {
        foam_sources: vec![FoamSource {
            radius: 6.0,
            rate: 3.0,
            deep: 1.0,
            ..Default::default()
        }],
        deep_foam_depth: 1.0,
        ..settings()
    });
    for _ in 0..30 {
        foam.step(1.0 / 30.0, |_| 0.0);
    }
    let foam = foam.frame();
    let v = view(Vec3::new(0.0, 10.0, 12.0), Vec3::ZERO)?;
    for (y, dry, visible) in [
        (-0.25, false, false),
        (-3.0, false, true),
        (-3.0, true, false),
    ] {
        let floor = quad(
            &r.gpu,
            [
                Vec3::new(-20.0, y, 20.0),
                Vec3::new(20.0, y, 20.0),
                Vec3::new(20.0, y, -20.0),
                Vec3::new(-20.0, y, -20.0),
            ],
        )?;
        let meshes = [unlit("bottom", &floor, [0.0, 0.0, 0.0, 1.0])];
        let mut intensity = |enabled: bool| -> Result<f32> {
            let world = with_effects(
                world_with(body.clone(), 20.0, 64),
                WaterEffects {
                    interaction: enabled.then(|| foam.clone()),
                    exclusions: if dry {
                        vec![engine_water::ExclusionBox {
                            box_from_water: Mat4::from_translation(Vec3::Y),
                            half_extent: Vec3::new(6.0, 0.3, 6.0),
                        }]
                    } else {
                        vec![]
                    },
                    ..Default::default()
                },
            );
            let (pixels, _) = r.render(&v, &meshes, Some(&world))?;
            Ok(luminance(pixel(&pixels, 80, 60)))
        };
        let gain = intensity(true)? - intensity(false)?;
        if visible {
            assert!(gain > 0.1, "deep foam gain {gain}");
        } else {
            assert!(gain.abs() < 0.005, "floor y={y} excluded={dry} gain={gain}");
        }
    }
    Ok(())
}
