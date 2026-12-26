//! Deterministic single-pixel transport fixtures for a Vulkan ray-query adapter.
mod common;

use common::*;
use engine_render_rt::{PathTracerParams, RtDevice, RtScene, transport::*};
use std::f32::consts::PI;

fn panel(scene: &mut RtScene, z: f32, x: f32, size: f32, material: u32) {
    let mesh = quad([
        [-size, -size, 0.],
        [-size, size, 0.],
        [size, size, 0.],
        [size, -size, 0.],
    ]);
    let id = scene.add_mesh(&mesh.data()).unwrap();
    let mut desc = instance(id, translation(x, 0., z));
    desc.material_index = material;
    scene.add_instance(&desc).unwrap();
}

fn params(bounces: u32) -> PathTracerParams {
    PathTracerParams {
        sky_horizon: [0.; 3],
        sky_zenith: [0.; 3],
        jitter: false,
        max_bounces: bounces,
        seed: 17,
        ..Default::default()
    }
}

fn sample(
    rt: &RtDevice,
    tracer: &mut ScenePathTracer,
    scene: &RtScene,
    p: PathTracerParams,
) -> [f32; 3] {
    let mut encoder = rt.device().create_command_encoder(&Default::default());
    tracer.record_frame(&mut encoder, scene, &p).unwrap();
    submit(rt, encoder);
    let data = read_texture(rt, tracer.output(), 16);
    let pixel: &[f32] = bytemuck::cast_slice(&data);
    assert_eq!(tracer.read_non_finite_samples().unwrap(), 0);
    assert_eq!(pixel[3], tracer.frame_count() as f32);
    assert!(pixel.iter().all(|x| x.is_finite() && *x >= 0.));
    [pixel[0], pixel[1], pixel[2]]
}

fn close(actual: [f32; 3], expected: [f32; 3]) {
    for (a, b) in actual.into_iter().zip(expected) {
        assert!((a - b).abs() < 0.001, "{actual:?} expected {expected:?}");
    }
}

#[test]
#[ignore = "requires Vulkan ray query"]
fn direct_lights_and_masked_shadow_visibility() {
    let rt = open();
    let mut scene = scene(&rt);
    panel(&mut scene, 1., 0., 2., 0);
    scene.commit().unwrap();
    let surface = PathMaterial::default();
    let sun = PathLight::Directional {
        direction: [-1., 0., 1.],
        irradiance: [PI * 2f32.sqrt(); 3],
    };
    let mut tracer = ScenePathTracer::new(&rt, 1, 1, &[surface], &[sun]).unwrap();
    close(sample(&rt, &mut tracer, &scene, params(0)), [1.; 3]);

    for (axis, expected) in [
        (None, 1.),
        (Some([0., 0., 1.]), 1.),
        (Some([1., 0., 0.]), 0.),
    ] {
        let light = match axis {
            None => PathLight::Point {
                position: [0.; 3],
                range: 100.,
                intensity: [PI; 3],
            },
            Some(direction) => PathLight::Spot {
                position: [0.; 3],
                range: 100.,
                intensity: [PI; 3],
                direction,
                inner_cos: 0.95,
                outer_cos: 0.8,
            },
        };
        tracer.set_shading(&[surface], &[light]).unwrap();
        close(sample(&rt, &mut tracer, &scene, params(0)), [expected; 3]);
    }

    // The blocker crosses the sun ray but misses the camera.
    panel(&mut scene, 0.5, 0.5, 0.15, 1);
    scene.commit().unwrap();
    tracer.set_shading(&[surface, surface], &[sun]).unwrap();
    close(sample(&rt, &mut tracer, &scene, params(0)), [0.; 3]);
    let hole = PathMaterial {
        base_color: [0.; 4],
        alpha_cutoff: 0.5,
        ..surface
    };
    tracer.set_shading(&[surface, hole], &[sun]).unwrap();
    close(sample(&rt, &mut tracer, &scene, params(0)), [1.; 3]);
}

#[test]
#[ignore = "requires Vulkan ray query"]
fn interpolated_srgb_and_cutout_reveal_emission() {
    let rt = open();
    let mut scene = scene(&rt);
    panel(&mut scene, 2., 0., 2., 1);
    panel(&mut scene, 1., 0., 1., 0);
    scene.commit().unwrap();
    let texture = PathTexture {
        width: 2,
        height: 1,
        rgba8: &[0, 0, 0, 0, 128, 255, 0, 255],
        uvs: &[[0., 0.], [0., 0.], [1.25, 0.], [1.25, 0.]],
    };
    let surface = PathMaterial {
        texture: Some(texture),
        alpha_cutoff: 0.5,
        ..Default::default()
    };
    let emitter = PathMaterial {
        emission: [2., 3., 4.],
        base_color: [0.; 4],
        ..Default::default()
    };
    let sun = PathLight::Directional {
        direction: [0., 0., 1.],
        irradiance: [PI; 3],
    };
    let mut tracer = ScenePathTracer::new(&rt, 1, 1, &[surface, emitter], &[sun]).unwrap();
    close(
        sample(&rt, &mut tracer, &scene, params(0)),
        [0.21586, 1., 0.],
    );
    let hole = PathMaterial {
        texture: Some(PathTexture {
            uvs: &[[0., 0.]; 4],
            ..texture
        }),
        ..surface
    };
    tracer.set_shading(&[hole, emitter], &[sun]).unwrap();
    close(
        sample(&rt, &mut tracer, &scene, params(0)),
        emitter.emission,
    );
}

#[test]
#[ignore = "requires Vulkan ray query"]
fn secondary_paths_distinguish_front_and_back_emitters() {
    let rt = open();
    let mut scene = scene(&rt);
    panel(&mut scene, 1., 0., 1., 0);
    panel(&mut scene, -1., 0., 10000., 1);
    panel(&mut scene, 2., 0., 10000., 2);
    scene.commit().unwrap();
    let red = PathMaterial {
        emission: [1., 0., 0.],
        ..Default::default()
    };
    let blue = PathMaterial {
        emission: [0., 0., 1.],
        ..Default::default()
    };
    let diffuse = PathMaterial {
        base_color: [0.5; 4],
        ..Default::default()
    };
    let mut tracer = ScenePathTracer::new(&rt, 1, 1, &[diffuse, red, blue], &[]).unwrap();
    close(sample(&rt, &mut tracer, &scene, params(0)), [0.; 3]);
    tracer.reset();
    close(sample(&rt, &mut tracer, &scene, params(1)), [0.5, 0., 0.]);
    let mirror = PathMaterial {
        roughness: 0.,
        metallic: 1.,
        ..diffuse
    };
    tracer.set_shading(&[mirror, red, blue], &[]).unwrap();
    close(sample(&rt, &mut tracer, &scene, params(1)), [0.5, 0., 0.]);
    let glossy = PathMaterial {
        roughness: 0.5,
        ..mirror
    };
    tracer.set_shading(&[glossy, red, blue], &[]).unwrap();
    let [r, g, b] = sample(&rt, &mut tracer, &scene, params(1));
    assert!(
        r > 0. && r < 0.5 && g == 0. && b == 0.,
        "glossy {r} {g} {b}"
    );
    let glass = PathMaterial {
        ior: 1.5,
        transmission: 1.,
        ..diffuse
    };
    tracer.set_shading(&[glass, red, blue], &[]).unwrap();
    close(
        sample(&rt, &mut tracer, &scene, params(1)),
        [0., 0., 0.5 / 2.25],
    );
    tracer.reset();
    let sky = PathTracerParams {
        mask: 0,
        sky_horizon: [2.; 3],
        ..params(1)
    };
    close(sample(&rt, &mut tracer, &scene, sky), [2.; 3]);
    close(sample(&rt, &mut tracer, &scene, sky), [2.; 3]);
    let mut encoder = rt.device().create_command_encoder(&Default::default());
    assert!(
        tracer
            .record_frame(&mut encoder, &scene, &params(MAX_BOUNCES + 1))
            .is_err()
    );
    assert_eq!(tracer.frame_count(), 2);
}
