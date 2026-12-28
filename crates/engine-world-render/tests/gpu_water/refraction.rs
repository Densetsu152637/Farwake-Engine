//! Measure positions and opacity in linear HDR. An orthographic view makes one metre
//! exactly eight pixels. A 20° tilt moves submerged edges right by 2.74 pixels.
use super::*;
use engine_render_pipeline::{names as engine_names, particles::ParticleBudget};
use engine_water::{ExclusionBox, WaterEffects};
use glam::Vec4;

#[path = "refraction_medium.rs"]
mod medium;
#[path = "refraction_optics.rs"]
mod optics;
#[path = "refraction_visibility.rs"]
mod visibility;

const ROW: u32 = SIZE[1] / 2;
const LEFT: u32 = SIZE[0] / 2 - 32;
const RIGHT: u32 = SIZE[0] / 2 + 32;

fn overhead() -> Result<ViewData> {
    let camera = Mat4::from_translation(15.0 * Vec3::Y)
        * Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    let clip = glam::camera::rh::proj::directx::orthographic(-10.0, 10.0, -7.5, 7.5, 0.1, 50.0);
    Ok(ViewData::new(ViewId::MAIN, camera, clip, SIZE, SIZE)?)
}

fn tilted(strength: f32) -> World {
    let mut water = surface(lake(20.0), Waves::Flat, 0.0);
    water.optics.absorption = [0.0; 3];
    water.optics.foam_intensity = 0.0;
    water.optics.refraction = strength;
    let mut world = world_with(water, 20.0, 32);
    world.resource_mut::<WaterRenderSet>().items[0].world_from_local =
        Mat4::from_rotation_z(20f32.to_radians()).to_cols_array_2d();
    world
}

fn frame(
    r: &mut Renderer,
    v: &ViewData,
    meshes: &[SceneMesh<'_>],
    world: Option<&World>,
) -> Result<HdrImage> {
    r.render_with_lights(v, meshes, world, &LightList { lights: vec![] })?;
    Ok(r.pipeline.read_scene_hdr(v.id)?)
}

// One-sided, so a 50% pane blends exactly once.
fn pane(gpu: &GpuContext, y: f32) -> Result<SceneMesh<'static>> {
    let vertices =
        [(-4.0, 4.0), (4.0, 4.0), (4.0, -4.0), (-4.0, -4.0)].map(|(x, z)| EngineVertex {
            position: [x, y, z],
            uv: [0.0; 2],
            color: [1.0; 4],
            normal: [0.0, 1.0, 0.0],
        });
    let mesh = GpuMesh::from_engine_vertices(&gpu.device, "pane", &vertices, &[0, 1, 2, 0, 2, 3])?;
    let mut draw = unlit("pane", &mesh, [1.0, 0.0, 0.0, 0.5]);
    draw.params.transparent = true;
    draw.params.cast_shadows = false;
    Ok(draw)
}

fn particle(r: &mut Renderer, y: f32, blend: ParticleBlend, soft: f32) -> Result<()> {
    let color = Vec4::new(1.0, 0.0, 0.0, 0.5);
    r.pipeline.advance_particles(
        ParticleTick {
            id: 1,
            dt: 0.25,
            origin: [0.0; 3],
        },
        &[ParticleEmitter {
            id: "drop".into(),
            capacity: 4,
            spawn_rate: 4.0,
            position: y * Vec3::Y,
            lifetime: [100.0; 2],
            speed: [0.0; 2],
            gravity: Vec3::ZERO,
            size: [4.0; 2],
            start_color: color,
            end_color: color,
            soft_distance: soft,
            blend,
            ..Default::default()
        }],
    )?;
    Ok(())
}

#[track_caller]
fn red(image: &HdrImage, column: u32, expected: f32) {
    let actual = image.pixel(column, ROW);
    assert!(
        (actual[0] - expected).abs() < 0.02,
        "x={column}: {actual:?}, expected red {expected}"
    );
}

#[track_caller]
fn footprint(image: &HdrImage) -> (u32, u32) {
    let mut bright = (0..SIZE[0]).filter(|&x| image.pixel(x, ROW)[0] >= 0.25);
    let first = bright.next().expect("missing red edge under clear water");
    (first, bright.next_back().expect("only one red pixel") + 1)
}

#[track_caller]
fn shift(straight: &HdrImage, bent: &HdrImage) {
    let (a, b) = footprint(straight);
    let (x, y) = footprint(bent);
    eprintln!("red edges [{a},{b}) -> [{x},{y})");
    assert_eq!((a, b), (LEFT, RIGHT));
    assert!((a + 2..=a + 4).contains(&x) && (b + 2..=b + 4).contains(&y));
    red(straight, 80, 0.49);
    red(bent, 80, 0.49);
    red(bent, LEFT, 0.0);
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn submerged_glass_refracts_and_keeps_its_transmission() -> Result<()> {
    let mut r = Renderer::new()?;
    let v = overhead()?;
    let mut glass = pane(&r.gpu, -4.0)?;
    glass.params.unlit = false;
    glass.params.emissive = [1.0, 0.0, 0.0];
    glass.params.glass = Some(Glass {
        transmission: 0.5,
        ior: 1.0,
        quality: GlassQuality::Refract,
        ..Default::default()
    });
    let mut floor = pane(&r.gpu, -7.0)?;
    floor.id = "floor";
    floor.world_from_local = Mat4::from_scale(Vec3::new(3.0, 1.0, 3.0));
    floor.params.transparent = false;
    floor.params.tint = [0.0, 0.8, 0.0, 1.0];
    let scene = [floor, glass];
    let dry = frame(&mut r, &v, &scene, None)?;
    let straight = frame(&mut r, &v, &scene, Some(&tilted(0.0)))?;
    let bent = frame(&mut r, &v, &scene, Some(&tilted(1.0)))?;
    shift(&straight, &bent);
    // Green from behind the pane survives its own transmission and the water.
    let green = dry.pixel(80, ROW)[1];
    assert!((green - 0.6).abs() < 0.02, "{green}");
    assert!((bent.pixel(80, ROW)[1] - 0.98 * green).abs() < 0.02);
    Ok(())
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn submerged_billboard_refracts_without_advancing_simulation() -> Result<()> {
    let mut r = Renderer::new()?;
    let v = overhead()?;
    particle(&mut r, -4.0, ParticleBlend::Alpha, 0.0)?;
    let before = r.pipeline.particle_report();
    let straight = frame(&mut r, &v, &[], Some(&tilted(0.0)))?;
    let bent = frame(&mut r, &v, &[], Some(&tilted(1.0)))?;
    shift(&straight, &bent);
    assert_eq!(r.pipeline.particle_report(), before);
    assert_eq!(
        r.pipeline
            .particle_view_report(v.id)
            .unwrap()
            .emitters_drawn,
        1
    );
    Ok(())
}

#[track_caller]
fn crossing(straight: &HdrImage, bent: &HdrImage) {
    assert_eq!(footprint(straight), (LEFT, RIGHT));
    let (x, y) = footprint(bent);
    assert_eq!(x, LEFT, "foreground moved");
    assert!(
        (RIGHT + 2..=RIGHT + 4).contains(&y),
        "submerged edge at {y}"
    );
    for image in [straight, bent] {
        red(image, 60, 0.50);
        red(image, 100, 0.49);
    }
    // At the waterline the shifted lookup lands on the foreground. Drawing
    // that part into the capture too would leave a ghost on the wet side.
    red(bent, 81, 0.0);
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn crossing_mesh_and_particle_split_at_the_surface_per_fragment() -> Result<()> {
    let mut r = Renderer::new()?;
    let v = overhead()?;
    let scene = [pane(&r.gpu, 0.0)?];
    let dry = frame(&mut r, &v, &scene, None)?;
    let straight = frame(&mut r, &v, &scene, Some(&tilted(0.0)))?;
    let bent = frame(&mut r, &v, &scene, Some(&tilted(1.0)))?;
    crossing(&straight, &bent);
    let mut off = v.clone();
    off.features.set(names::WATER, false);
    assert_eq!(frame(&mut r, &off, &scene, Some(&tilted(1.0)))?, dry);

    particle(&mut r, 0.0, ParticleBlend::Additive, 0.0)?;
    let straight = frame(&mut r, &v, &[], Some(&tilted(0.0)))?;
    let bent = frame(&mut r, &v, &[], Some(&tilted(1.0)))?;
    crossing(&straight, &bent);
    Ok(())
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn opaque_occlusion_exclusions_and_view_switches_bound_the_capture() -> Result<()> {
    let mut r = Renderer::new()?;
    let mut v = overhead()?;
    let mut glass = pane(&r.gpu, -5.0)?;
    glass.params.tint[1] = 0.8;
    particle(&mut r, -4.0, ParticleBlend::Alpha, 0.25)?;
    let world = tilted(1.0);
    let scene = [glass.clone()];
    let overlap = frame(&mut r, &v, &scene, Some(&world))?;
    red(&overlap, 80, 0.735);
    // Only the mesh emits green. The nearer particle covers half of it.
    let green = overlap.pixel(80, ROW)[1];
    assert!((green - 0.196).abs() < 0.02, "green after particle {green}");
    assert_eq!(r.status.get().draw_calls, 2);
    // Both behind a submerged solid.
    let mut wall = pane(&r.gpu, -2.0)?;
    wall.id = "wall";
    wall.params.transparent = false;
    wall.params.tint = [0.0, 0.0, 1.0, 1.0];
    let hidden = frame(&mut r, &v, &[glass.clone(), wall.clone()], Some(&world))?;
    red(&hidden, 80, 0.0);
    assert!(hidden.pixel(80, ROW)[2] > 0.95);
    // Moving the wall in front of the entire lake must preserve its edges.
    wall.world_from_local = Mat4::from_translation(6.0 * Vec3::Y);
    let foreground = [glass, wall];
    let wet = frame(&mut r, &v, &foreground, Some(&world))?;
    let dry = frame(&mut r, &v, &foreground, None)?;
    for x in LEFT..RIGHT {
        assert_eq!(wet.pixel(x, ROW), dry.pixel(x, ROW), "solid at x={x}");
    }
    v.features.set(engine_names::TRANSPARENT, false);
    red(&frame(&mut r, &v, &scene, Some(&world))?, 80, 0.49);
    v.features.set(engine_names::PARTICLES, false);
    red(&frame(&mut r, &v, &scene, Some(&world))?, 80, 0.0);
    assert_eq!(r.status.get().draw_calls, 1, "unused separator");
    v.features.set(engine_names::TRANSPARENT, true);
    red(&frame(&mut r, &v, &scene, Some(&world))?, 80, 0.49);
    let cave = effects::with_effects(
        world,
        WaterEffects {
            exclusions: vec![ExclusionBox {
                box_from_water: Mat4::IDENTITY,
                half_extent: Vec3::splat(10.0),
            }],
            ..Default::default()
        },
    );
    let through = frame(&mut r, &v, &scene, Some(&cave))?;
    assert_eq!(footprint(&through), (LEFT, RIGHT));
    red(&through, 80, 0.5);
    Ok(())
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn water_respects_the_particle_budget_and_soft_gap_behind_it() -> Result<()> {
    let mut r = Renderer::new()?;
    let v = overhead()?;
    let mut floor = pane(&r.gpu, -4.5)?;
    floor.params.transparent = false;
    floor.params.tint = [0.0, 0.0, 0.0, 1.0];
    let scene = [floor];
    particle(&mut r, -4.0, ParticleBlend::Alpha, 1.0)?;
    let world = tilted(1.0);
    r.pipeline
        .set_half_resolution_particles(["drop".into()].into())?;
    let soft = r
        .gpu
        .adapter
        .get_downlevel_capabilities()
        .flags
        .contains(wgpu::DownlevelFlags::READ_ONLY_DEPTH_STENCIL);
    // Adapters without sampleable read-only depth use hard billboards.
    let intensity = if soft { 0.245 } else { 0.49 };
    for (budget, expected) in [(0, 0.0), (u64::MAX, intensity)] {
        r.pipeline.set_particle_budget(Some(ParticleBudget {
            batch: false,
            pixels: budget,
            cosmetics: [("drop".into(), 1)].into(),
        }))?;
        red(&frame(&mut r, &v, &scene, Some(&world))?, 80, expected);
        let report = r.pipeline.particle_view_report(v.id).unwrap();
        assert_eq!(report.skipped, usize::from(budget == 0));
        assert_eq!(report.instances, u32::from(budget != 0));
        assert_eq!(report.half_resolution, 0);
        assert_eq!(report.resolution_fallbacks, usize::from(budget != 0));
        assert_eq!(r.status.get().draw_calls, 1 + usize::from(budget != 0));
    }
    let mut off = v.clone();
    off.features.set(names::WATER, false);
    let dry = frame(&mut r, &off, &scene, Some(&world))?;
    let report = r.pipeline.particle_view_report(v.id).unwrap();
    assert_eq!(report.half_resolution, usize::from(soft));
    assert_eq!(report.composites, usize::from(soft));
    assert_eq!(report.resolution_fallbacks, usize::from(!soft));
    assert_eq!(dry, frame(&mut r, &v, &scene, None)?);
    Ok(())
}

// The first entry point has no fragment position. The second supplies its
// own depth and an early return, even though the vertices are in front.
const CUSTOM: &str = r#"
#import engine::material
@vertex fn vs_main(v: EngineVertex) -> @builtin(position) vec4<f32> {
    return engine_clip_from_world() * vec4<f32>(v.position, 1.0);
}
@fragment fn fs_main() -> @location(0) vec4<f32> {
    return vec4<f32>(1.0, 0.0, 0.0, 0.5);
}
"#;

const CUSTOM_DEPTH: &str = r#"
#import engine::material
struct Input { @builtin(position) projected: vec4<f32>, }
struct Pixel { @builtin(frag_depth) z: f32, @location(0) rgba: vec4<f32>, }
@vertex fn vs_main(v: EngineVertex) -> Input {
    return Input(engine_clip_from_world() * vec4<f32>(v.position, 1.0));
}
@fragment fn fs_main(sampled: Input) -> Pixel {
    if sampled.projected.x < 20.0 {
        return Pixel(0.1, vec4<f32>(0.0));
    }
    return Pixel(0.38, vec4<f32>(1.0, 0.0, 0.0, 0.5));
}
"#;

#[test]
#[ignore = "requires a native GPU adapter"]
fn custom_fragment_programs_refract_at_their_final_depth() -> Result<()> {
    let mut r = Renderer::new()?;
    let v = overhead()?;
    let mut crossing_pane = pane(&r.gpu, 0.0)?;
    crossing_pane.shader = Some(CUSTOM);
    let scene = [crossing_pane];
    let straight = frame(&mut r, &v, &scene, Some(&tilted(0.0)))?;
    let bent = frame(&mut r, &v, &scene, Some(&tilted(1.0)))?;
    crossing(&straight, &bent);

    let mut deeper = pane(&r.gpu, 4.0)?;
    deeper.shader = Some(CUSTOM_DEPTH);
    let scene = [deeper];
    let straight = frame(&mut r, &v, &scene, Some(&tilted(0.0)))?;
    let bent = frame(&mut r, &v, &scene, Some(&tilted(1.0)))?;
    shift(&straight, &bent);
    Ok(())
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn submerged_opacity_and_absorption_end_at_the_particle_even_over_sky() -> Result<()> {
    let mut r = Renderer::new()?;
    let v = overhead()?;
    particle(&mut r, -4.0, ParticleBlend::Alpha, 0.0)?;
    let mut water = surface(lake(20.0), Waves::Flat, 0.0);
    water.optics.foam_intensity = 0.0;
    water.optics.absorption = [0.25; 3];
    let world = world_with(water, 20.0, 32);
    // 4 m of water at 0.25 per metre. Using the sky path instead would
    // extinguish the drop. Blending it after water would leave it at 0.5.
    let image = frame(&mut r, &v, &[], Some(&world))?;
    red(&image, 80, 0.49 * (-1.0f32).exp());
    Ok(())
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn a_submerged_pane_gets_air_fog_once_at_the_surface() -> Result<()> {
    let (mut r, controls) = renderer_with_fog()?;
    let mut glass = pane(&r.gpu, -2.0)?;
    glass.world_from_local = Mat4::from_scale(Vec3::new(4.0, 1.0, 4.0));
    glass.params.tint[3] = 1.0;
    let scene = [glass];
    let mut water = surface(lake(50.0), Waves::Flat, 0.0);
    water.optics.absorption = [0.0; 3];
    water.optics.foam_intensity = 0.0;
    water.optics.refraction = 0.0;
    let world = world_with(water, 50.0, 16);
    let eye = Vec3::new(0.0, 5.0, 10.0);
    let v = view(eye, Vec3::new(0.0, 0.0, -2.0))?;
    let clear = scene_hdr(&mut r, &v, &scene, &world, false)?.pixel(80, ROW);
    assert!(clear[0] > 0.8 && clear[1] < 0.1, "{clear:?}");
    let fog = FogFrame::new(thick_air(), eye.as_dvec3().to_array(), 0.0)?;
    controls.set(v.id, Some(fog))?;
    let fogged = scene_hdr(&mut r, &v, &scene, &world, true)?;
    let dir = pixel_dir(&v, 80, ROW);
    let expected = through_air(thick_air(), eye, dir, eye.y / -dir.y, clear)?;
    close_hdr(fogged.pixel(80, ROW), expected, 0.03, "submerged pane");
    Ok(())
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn the_refraction_budget_precedes_marking_and_releases_unused_targets() -> Result<()> {
    let mut r = Renderer::new()?;
    let mut v = overhead()?;
    let scene = [pane(&r.gpu, -4.0)?];
    let mut world = tilted(1.0);
    let retained = |r: &Renderer| {
        r.pipeline
            .targets(ViewId::MAIN)
            .map_or(0, |t| t.refraction_bytes())
    };
    let bytes = 20 * u64::from(SIZE[0]) * u64::from(SIZE[1]);
    world.insert_resource(water::WaterRefractionBudget { bytes: bytes - 1 });
    let rejected = frame(&mut r, &v, &scene, Some(&world)).unwrap_err();
    assert!(
        format!("{rejected:#}").contains("view budget"),
        "{rejected:#}"
    );
    assert_eq!(retained(&r), 0);
    world.insert_resource(water::WaterRefractionBudget { bytes });
    let good = frame(&mut r, &v, &scene, Some(&world))?;
    red(&good, 80, 0.49);
    assert_eq!(retained(&r), bytes);
    assert_eq!(frame(&mut r, &v, &scene, Some(&world))?, good);
    v.render_size = [SIZE[0] / 2, SIZE[1] / 2];
    frame(&mut r, &v, &scene, Some(&world))?;
    assert_eq!(retained(&r), bytes / 4);
    world.insert_resource(water::WaterRefractionBudget { bytes: 0 });
    assert!(frame(&mut r, &v, &scene, Some(&world)).is_err());
    assert_eq!(retained(&r), 0);
    frame(&mut r, &v, &[], Some(&world))?;
    assert_eq!(retained(&r), 0);
    world.insert_resource(water::WaterRefractionBudget { bytes });
    frame(&mut r, &v, &scene, Some(&world))?;
    assert_eq!(retained(&r), bytes / 4);
    v.features.set(engine_names::TRANSPARENT, false);
    frame(&mut r, &v, &scene, Some(&world))?;
    assert_eq!(retained(&r), 0);
    Ok(())
}
