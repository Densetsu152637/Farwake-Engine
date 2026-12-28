//! Authored opacity, the water path to a surface and the path through glass.
use super::*;

fn absorbing(coefficient: f32) -> World {
    let mut water = surface(lake(40.0), Waves::Flat, 0.0);
    water.optics.absorption = [coefficient; 3];
    water.optics.foam_intensity = 0.0;
    water.optics.refraction = 0.0;
    world_with(water, 40.0, 32)
}

fn red_graph(alpha: f32) -> String {
    let graph = serde_json::from_value(serde_json::json!({
        "version": 1, "kind": "material",
        "nodes": [
            {"id": "red", "node_type": "vec3", "params": {"value": [1.0,0.0,0.0]}},
            {"id": "amount", "node_type": "scalar", "params": {"value": alpha}},
            {"id": "out", "node_type": "material_output"}
        ],
        "edges": [
            {"from": {"node": "red", "port": "value"}, "to": {"node": "out", "port": "base_color"}},
            {"from": {"node": "amount", "port": "value"}, "to": {"node": "out", "port": "alpha"}}
        ]
    }))
    .unwrap();
    engine_material_graph::compile_material(&graph)
        .unwrap()
        .source
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn graph_alpha_applies_to_dry_foreground_and_submerged_blends() -> Result<()> {
    let mut r = Renderer::new()?;
    let v = overhead()?;
    let graph = red_graph(0.35);
    let mut glass = pane(&r.gpu, -4.0)?;
    glass.params.tint = [1.0; 4];
    glass.shader = Some(&graph);
    let wet = absorbing(0.0);
    let scene = std::slice::from_ref(&glass);
    red(&frame(&mut r, &v, scene, None)?, 80, 0.35);
    red(&frame(&mut r, &v, scene, Some(&wet))?, 80, 0.35 * 0.98);
    glass.world_from_local = Mat4::from_translation(Vec3::Y * 6.0);
    red(&frame(&mut r, &v, &[glass], Some(&wet))?, 80, 0.35);
    Ok(())
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn derived_lit_and_graph_programs_absorb_once_like_the_builtin() -> Result<()> {
    let mut r = Renderer::new()?;
    let v = overhead()?;
    let graph = red_graph(0.5);
    let comment = format!("{LIT_WGSL}\n// unchanged material\n");
    let wet = absorbing(0.25);
    let mut values = Vec::new();
    for shader in [None, Some(comment.as_str()), Some(graph.as_str())] {
        let mut draw = pane(&r.gpu, -4.0)?;
        draw.shader = shader;
        let image = frame(&mut r, &v, &[draw], Some(&wet))?;
        red(&image, 80, 0.49 * (-1.0f32).exp());
        values.push(image.pixel(80, ROW)[0]);
    }
    assert!(
        values.iter().all(|value| (value - values[0]).abs() < 0.002),
        "{values:?}"
    );
    Ok(())
}

#[test]
#[ignore = "requires a native GPU adapter"]
fn transmitted_floor_keeps_its_water_path_and_gets_air_fog_once() -> Result<()> {
    let (mut r, controls) = renderer_with_fog()?;
    let mut v = overhead()?;
    let wet = absorbing(0.2);
    let mut floor = pane(&r.gpu, -10.0)?;
    floor.id = "floor";
    floor.params.transparent = false;
    floor.params.tint = [1.0; 4];
    let mut glass = pane(&r.gpu, -1.0)?;
    glass.params.unlit = false;
    glass.params.tint = [0.0, 0.0, 0.0, 1.0];
    let fog = FogFrame::new(thick_air(), v.camera_position().as_dvec3().to_array(), 0.0)?;
    controls.set(v.id, Some(fog))?;
    let snapshots = r.gpu.device.limits().max_storage_buffers_per_shader_stage >= 8
        && r.gpu
            .adapter
            .get_downlevel_capabilities()
            .flags
            .contains(wgpu::DownlevelFlags::DEPTH_TEXTURE_AND_BUFFER_COPIES);
    for air in [false, true] {
        v.features.set(FOG_FEATURE, air);
        let bare = frame(&mut r, &v, std::slice::from_ref(&floor), Some(&wet))?;
        let expected = bare.pixel(80, ROW);
        if !air {
            red(&bare, 80, 0.98 * (-2.0f32).exp());
        }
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
            if transmission == 1.0 {
                for c in 0..3 {
                    assert!(
                        (actual[c] - expected[c]).abs() < 0.003,
                        "air={air}: {actual:?} vs {expected:?}"
                    );
                }
            } else if !air {
                assert!(
                    (actual[0] - transmission * expected[0]).abs() < 0.003,
                    "{actual:?}"
                );
            }
        }
        // The ordinary glass pass still has the original, fogged snapshot.
        // A temporary water-corrected background must not leak into it.
        let mut foreground = glass.clone();
        foreground.world_from_local = Mat4::from_translation(3.0 * Vec3::Y);
        let scene = [floor.clone(), foreground];
        let dry = frame(&mut r, &v, &scene, None)?;
        let above = frame(&mut r, &v, &scene, Some(&wet))?;
        if snapshots {
            assert_eq!(above.pixel(80, ROW), dry.pixel(80, ROW));
        } else {
            // Without a snapshot, ordinary scalar alpha blends the pane into
            // the current water colour. Its own fogged radiance is unchanged.
            let dry_floor = frame(&mut r, &v, std::slice::from_ref(&floor), None)?;
            let delta = 0.35 * (expected[0] - dry_floor.pixel(80, ROW)[0]);
            red(&above, 80, dry.pixel(80, ROW)[0] + delta);
        }
    }
    Ok(())
}
