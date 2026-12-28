//! Air, water and dry ray segments must be independent of the draw path.
use super::*;
use engine_project::world::water::WaterEffectsSet;
use engine_water::{Deformer, InteractionField, InteractionSettings, RiverSettings, RiverSpline};

#[path = "refraction_boundaries.rs"]
mod boundaries;

fn medium(shape: WaterShape, waves: Waves) -> WaterSurface {
    let mut water = surface(shape, waves, 0.0);
    water.optics.absorption = [0.2; 3];
    water.optics.fog_density = 0.0;
    water.optics.foam_intensity = 0.0;
    water.optics.refraction = 0.0;
    water
}

fn pond(exclusions: Vec<ExclusionBox>) -> World {
    let water = medium(lake(40.0), Waves::Flat);
    effects::with_effects(
        world_with(water, 40.0, 32),
        WaterEffects {
            exclusions,
            ..Default::default()
        },
    )
}

fn dry(x: f32, y: f32, half: f32) -> ExclusionBox {
    ExclusionBox {
        box_from_water: Mat4::from_translation(Vec3::new(-x, -y, 0.0)),
        half_extent: Vec3::new(2.0, half, 2.0),
    }
}

fn looking_up() -> Result<ViewData> {
    let camera =
        Mat4::from_translation(-Vec3::Y) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
    let clip = glam::camera::rh::proj::directx::orthographic(-10.0, 10.0, -7.5, 7.5, 0.1, 50.0);
    Ok(ViewData::new(ViewId::MAIN, camera, clip, SIZE, SIZE)?)
}

fn ceiling(gpu: &GpuContext, height: f32, blended: bool) -> Result<SceneMesh<'static>> {
    let mut draw = pane(gpu, -height)?;
    draw.params.transparent = blended;
    draw.params.tint = [1.0; 4];
    draw.world_from_local = Mat4::from_rotation_x(std::f32::consts::PI);
    Ok(draw)
}

#[track_caller]
fn expect_red(image: &HdrImage, expected: f32) {
    let pixel = image.pixel(80, ROW);
    assert!(
        (pixel[0] - expected).abs() < 0.004,
        "{pixel:?}, red should be {expected}"
    );
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn the_air_above_water_has_no_water_absorption_and_fogs_every_layer() -> Result<()> {
    let (mut r, controls) = renderer_with_fog()?;
    let mut v = looking_up()?;
    let wet = pond(vec![]);
    let mut air = thick_air();
    air.albedo = [0.0; 3];
    let fog = FogFrame::new(air, v.camera_position().as_dvec3().to_array(), 0.0)?;
    controls.set_submerged(v.id, fog, Vec::new())?;
    particle(&mut r, 9.0, ParticleBlend::Alpha, 0.0)?;
    for density in [0.0f32, 0.08] {
        v.features.set(FOG_FEATURE, density > 0.0);
        v.features.set(engine_names::PARTICLES, false);
        // The camera is 1 m below the water. Only the air path changes with height.
        for height in [2.0, 9.0] {
            for blended in [false, true] {
                let draw = ceiling(&r.gpu, height, blended)?;
                let image = frame(&mut r, &v, &[draw], Some(&wet))?;
                expect_red(&image, (-0.2 - density * height).exp());
            }
        }
        v.features.set(engine_names::PARTICLES, true);
        let sprite = frame(&mut r, &v, &[], Some(&wet))?;
        expect_red(&sprite, 0.5 * (-0.2 - density * 9.0).exp());
    }
    Ok(())
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn dry_intervals_clip_opaque_panes_and_particles_at_each_fragment() -> Result<()> {
    let mut r = Renderer::new()?;
    let mut v = overhead()?;
    particle(&mut r, -4.0, ParticleBlend::Alpha, 0.0)?;
    for (offset, metres) in [(0.0, 2.0f32), (10.0, 4.0)] {
        let wet = pond(vec![dry(offset, -2.0, 1.0)]);
        let expected = 0.98 * (-0.2 * metres).exp();
        v.features.set(engine_names::PARTICLES, false);
        for blended in [false, true] {
            let mut draw = pane(&r.gpu, -4.0)?;
            draw.params.transparent = blended;
            draw.params.tint = [1.0; 4];
            expect_red(&frame(&mut r, &v, &[draw], Some(&wet))?, expected);
        }
        // A pane halfway through the dry box has only crossed the first wet metre.
        let near = pane(&r.gpu, -2.0)?;
        let distance = if offset == 0.0 { 1.0f32 } else { 2.0 };
        expect_red(
            &frame(&mut r, &v, &[near], Some(&wet))?,
            0.49 * (-0.2 * distance).exp(),
        );
        v.features.set(engine_names::PARTICLES, true);
        expect_red(&frame(&mut r, &v, &[], Some(&wet))?, expected * 0.5);
    }
    Ok(())
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn the_last_dry_box_uses_its_own_water_and_preserves_clustered_light() -> Result<()> {
    let mut r = Renderer::new()?;
    let mut v = overhead()?;
    v.features.set(engine_names::CLUSTERS, true);
    let mut lit = pane(&r.gpu, -4.0)?;
    lit.params.unlit = false;
    let scene = [lit];
    let lights = LightList {
        lights: vec![Light::point(Vec3::ZERO, Vec3::ONE, 80.0, 10.0)],
    };
    let mut render = |world: &World| -> Result<f32> {
        let (_, report) = r.render_with_lights(&v, &scene, Some(world), &lights)?;
        assert_eq!(report.lighting.clustered, 1);
        Ok(r.pipeline.read_scene_hdr(v.id)?.pixel(80, ROW)[0])
    };
    let baseline = render(&pond(vec![]))?;
    assert!(
        baseline > 0.03,
        "the pane needs its local light: {baseline}"
    );
    let far = dry(10.0, -2.0, 1.0);
    let off_ray = render(&pond(vec![far]))?;
    assert!(
        (off_ray - baseline).abs() < 0.002,
        "{off_ray} vs {baseline}"
    );

    // Fill all 64 body slots. Only the last of 512 boxes intersects the ray.
    let mut boxes = vec![far; 7];
    boxes.push(dry(0.0, -2.0, 1.0));
    let mut world = pond(boxes);
    for index in 0..63 {
        let mut other = world
            .resource::<WaterRenderSet>()
            .items
            .last()
            .unwrap()
            .clone();
        other.id = format!("far-{index}");
        other.world_from_local = Mat4::from_translation(Vec3::X * 150.0).to_cols_array_2d();
        world.resource_mut::<WaterEffectsSet>().bodies.insert(
            other.id.clone(),
            Arc::new(WaterEffects {
                exclusions: vec![far; 8],
                ..Default::default()
            }),
        );
        world
            .resource_mut::<WaterRenderSet>()
            .items
            .insert(0, other);
    }
    let expected = baseline * 0.4f32.exp();
    let shortened = render(&world)?;
    assert!(
        (shortened - expected).abs() < 0.004,
        "{shortened} vs {expected}"
    );
    assert_eq!(render(&pond(vec![]))?, baseline);
    Ok(())
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn dry_box_storage_obeys_the_view_budget_and_releases_the_cluster_copy() -> Result<()> {
    let mut r = Renderer::new()?;
    let v = overhead()?;
    let scene = [pane(&r.gpu, -4.0)?];
    let mut wet = pond(vec![dry(0.0, -2.0, 1.0)]);
    // Three byte planes, one HDR layer, the cluster header and counts, one box.
    let targets = 20 * u64::from(SIZE[0]) * u64::from(SIZE[1]);
    let bytes = targets + 64 + 16 * 9 * 24 * 4 + 80;
    wet.insert_resource(water::WaterRefractionBudget { bytes: bytes - 1 });
    let rejected = frame(&mut r, &v, &scene, Some(&wet)).unwrap_err();
    assert!(
        format!("{rejected:#}").contains("view budget"),
        "{rejected:#}"
    );
    let retained = |r: &Renderer| r.pipeline.targets(v.id).map_or(0, |t| t.refraction_bytes());
    assert_eq!(retained(&r), 0);
    wet.insert_resource(water::WaterRefractionBudget { bytes });
    frame(&mut r, &v, &scene, Some(&wet))?;
    assert_eq!(retained(&r), bytes);
    frame(&mut r, &v, &scene, Some(&pond(vec![])))?;
    assert_eq!(retained(&r), targets);
    frame(&mut r, &v, &[], Some(&wet))?;
    assert_eq!(retained(&r), 0);
    Ok(())
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn disabling_the_surface_still_limits_the_underwater_ray() -> Result<()> {
    let mut r = Renderer::new()?;
    let mut v = looking_up()?;
    v.features.set(names::WATER, false);
    let scene = [ceiling(&r.gpu, 9.0, false)?];
    for (boxes, metres) in [
        (vec![], 1.0f32),
        (vec![dry(10.0, -0.5, 0.25)], 1.0),
        (vec![dry(0.0, -0.5, 0.25)], 0.5),
    ] {
        let wet = pond(boxes);
        let image = frame(&mut r, &v, &scene, Some(&wet))?;
        assert_eq!(r.status.get().underwater.as_deref(), Some("lake"));
        expect_red(&image, (-0.2 * metres).exp());
    }
    Ok(())
}

fn grid() -> InteractionSettings {
    InteractionSettings {
        enabled: true,
        size: [16.0; 2],
        resolution: 32,
        ..Default::default()
    }
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn underwater_only_releases_replaced_and_removed_ripple_frames() -> Result<()> {
    let mut r = Renderer::new()?;
    let mut v = looking_up()?;
    v.features.set(names::WATER, false);
    let mut prior = std::sync::Weak::new();
    for index in 0..4 {
        let id = format!("lake-{index}");
        let mut wet = pond(vec![]);
        wet.resource_mut::<WaterRenderSet>().items[0]
            .id
            .clone_from(&id);
        let snapshot = InteractionField::new(grid()).unwrap().frame();
        let weak = Arc::downgrade(&snapshot);
        let own = WaterEffects {
            interaction: Some(snapshot),
            exclusions: vec![dry(10.0, -0.5, 0.25)],
            ..Default::default()
        };
        wet.resource_mut::<WaterEffectsSet>()
            .bodies
            .insert(id, Arc::new(own));
        frame(&mut r, &v, &[], Some(&wet))?;
        drop(wet);
        assert!(prior.upgrade().is_none(), "retained the previous water");
        assert!(
            weak.upgrade().is_some(),
            "the active cache was not exercised"
        );
        prior = weak;
    }
    let mut empty = pond(vec![]);
    empty.resource_mut::<WaterRenderSet>().items.clear();
    frame(&mut r, &v, &[], Some(&empty))?;
    assert!(prior.upgrade().is_none(), "retained the final water");
    Ok(())
}

fn river(crest: bool, raised: bool) -> World {
    let ribbon = RiverSpline::new(&RiverSettings {
        points: vec![[0.0, 0.0, -12.0], [0.0, 0.0, 12.0]],
        widths: vec![12.0],
        subdivisions: 32,
        ..Default::default()
    })
    .unwrap();
    let phase = std::f32::consts::FRAC_PI_2;
    let wave = GerstnerSet::deep(&[GerstnerWave {
        wavelength: 32.0,
        amplitude: 0.5,
        steepness: 0.0,
        phase: if crest { phase } else { -phase },
        ..Default::default()
    }])
    .unwrap();
    let water = medium(
        WaterShape::River(Arc::new(ribbon)),
        Waves::Gerstner(Arc::new(wave)),
    );
    let mut wet = world_with(water, 40.0, 128);
    wet.resource_mut::<WaterRenderSet>().items[0].kind = WaterKind::River;
    let interaction = raised.then(|| {
        InteractionField::new(InteractionSettings {
            deformers: vec![Deformer {
                amplitude: 0.8,
                half_extent: [7.0; 2],
                ..Default::default()
            }],
            ..grid()
        })
        .unwrap()
        .frame()
    });
    effects::with_effects(
        wet,
        WaterEffects {
            interaction,
            ..Default::default()
        },
    )
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn river_ribbon_and_camera_agree_on_wave_and_interaction_height() -> Result<()> {
    let mut r = Renderer::new()?;
    let eye = Vec3::Y * 0.1;
    let camera = view(eye, eye - Vec3::Z)?;
    let mut floor = pane(&r.gpu, -2.0)?;
    floor.params.transparent = false;
    floor.params.tint = [1.0; 4];
    for (crest, raised) in [(true, false), (false, false), (false, true)] {
        let wet = river(crest, raised);
        let set = wet.resource::<WaterRenderSet>();
        let extra = wet.resource::<WaterEffectsSet>();
        let under = water::camera_underwater_with_effects(set, Some(extra), eye);
        assert_eq!(under.is_some(), crest || raised);
        frame(&mut r, &camera, &[], Some(&wet))?;
        assert_eq!(r.status.get().underwater.is_some(), crest || raised);
        // Straight down onto the same wave. The floor is two metres below rest.
        let wave = if crest { 0.5 } else { -0.5 };
        let added = extra.bodies["lake"]
            .interaction
            .as_ref()
            .map_or(0.0, |f| f.sample(Vec2::ZERO).height);
        let image = frame(
            &mut r,
            &overhead()?,
            std::slice::from_ref(&floor),
            Some(&wet),
        )?;
        expect_red(&image, 0.98 * (-0.2 * (2.0 + wave + added)).exp());
    }
    Ok(())
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn straight_glass_keeps_the_bent_floor_path_at_a_tilted_surface() -> Result<()> {
    let (mut r, controls) = renderer_with_fog()?;
    let mut v = overhead()?;
    let mut wet = tilted(1.0);
    {
        let mut set = wet.resource_mut::<WaterRenderSet>();
        Arc::make_mut(&mut set.items[0].surface).optics.absorption = [1.0; 3];
    }
    let mut floor = pane(&r.gpu, -1.0)?;
    floor.id = "floor";
    floor.params.transparent = false;
    floor.params.tint = [1.0; 4];
    let mut glass = pane(&r.gpu, -0.25)?;
    glass.params.unlit = false;
    glass.params.tint = [0.0, 0.0, 0.0, 1.0];
    let fog = FogFrame::new(thick_air(), v.camera_position().as_dvec3().to_array(), 0.0)?;
    controls.set(v.id, Some(fog))?;
    for air in [false, true] {
        v.features.set(FOG_FEATURE, air);
        let bare = frame(&mut r, &v, std::slice::from_ref(&floor), Some(&wet))?.pixel(80, ROW);
        assert!(bare[0] > 0.05, "{bare:?}");
        for transmission in [1.0, 0.35] {
            glass.params.glass = Some(Glass {
                transmission,
                ior: 1.0,
                thickness: 0.0,
                quality: GlassQuality::Refract,
                ..Default::default()
            });
            let scene = [floor.clone(), glass.clone()];
            let actual = frame(&mut r, &v, &scene, Some(&wet))?.pixel(80, ROW);
            for c in 0..3 {
                assert!(
                    (actual[c] - bare[c] * transmission).abs() < 0.003,
                    "air={air} transmission={transmission}: {actual:?} vs {bare:?}"
                );
            }
        }
    }
    Ok(())
}
