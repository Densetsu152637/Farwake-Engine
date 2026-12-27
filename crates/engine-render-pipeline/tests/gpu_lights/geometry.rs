use super::*;

#[test]
#[ignore = "requires a GPU adapter"]
fn geometry_diffusion_scales_thickness_and_stops_at_creases() -> Result<()> {
    let gpu = gpu()?;
    let mut pipeline = ScenePipeline::new(gpu.clone())?;
    let view = top_view([65; 2], Vec3::ZERO, 4., 2.);
    let vertex = |x, z| EngineVertex {
        position: [x, 0., z],
        uv: [0.; 2],
        color: [1.; 4],
        normal: [0., 1., 0.],
    };
    let mut sample = |depth, reach, scale, lights: &LightList| -> Result<f32> {
        let mesh = GpuMesh::from_engine_vertices_with_uv2(
            &gpu.device,
            "baked patch",
            &[
                vertex(-1., -1.),
                vertex(1., -1.),
                vertex(1., 1.),
                vertex(-1., 1.),
            ],
            &[[depth, reach]; 4],
            &[0, 3, 2, 0, 2, 1],
        )?;
        let mut patch = draw(
            "patch",
            &mesh,
            Mat4::from_scale(Vec3::new(1., scale, 1.)),
            None,
        );
        patch.params.subsurface = Some(Subsurface {
            distance: [0.4; 3],
            strength: 1.,
            tint: [1.; 3],
            thickness: None,
            thickness_from_red: false,
            quality: SubsurfaceQuality::Geometry,
        });
        Ok(render(&mut pipeline, &view, &[patch], lights)?
            .0
            .pixel(32, 32)[0])
    };
    let back = LightList {
        lights: vec![Light::directional(Vec3::Y, Vec3::ONE, 3.)],
    };
    let thin = sample(0.1, 1., 1., &back)?;
    let thick = sample(0.5, 1., 1., &back)?;
    let scaled = sample(0.1, 1., 5., &back)?;
    assert!(
        thin > thick + 0.1 && (thick - scaled).abs() < 0.001,
        "{thin} {thick} {scaled}"
    );
    let spot = LightList {
        lights: vec![Light::spot(
            Vec3::new(0.4, 1., 0.),
            Vec3::NEG_Y,
            Vec3::ONE,
            4.,
            8.,
            0.06,
            0.12,
        )],
    };
    let flat = sample(1., 1., 1., &spot)?;
    let fold = sample(1., 0., 1., &spot)?;
    assert!(flat > fold + 0.05, "{flat} {fold}");
    Ok(())
}
