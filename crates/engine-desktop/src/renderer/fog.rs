//! Map the authored camera fog and fog volumes into the native per-view controls.

use crate::error::{Context, Result};
use bevy_ecs::world::World;
use engine_project::rendering3d::{
    FOG_FEATURE, Fog3D, FogVolumeInstance3D, FogVolumeShape3D, SceneRenderFrame,
};
use engine_project::world::water::{WaterEffectsSet, WaterRenderSet};
use engine_render_pipeline::ViewData;
use engine_render_pipeline::fog::{
    FogControls, FogFrame, FogSettings, FogVolume, FogVolumeShape, FroxelSettings,
    absolute_position,
};

/// The fog of the authored settings. Every authored fog gets the default froxel
/// grid, so lights with shadows cast them into the fog and lights other than
/// the sun scatter; neither the grid nor the noise octaves are authored yet.
fn settings(authored: &Fog3D) -> FogSettings {
    FogSettings {
        density: authored.density,
        height_falloff: authored.height_falloff,
        base_height: authored.base_height,
        albedo: authored.albedo,
        anisotropy: authored.anisotropy,
        sun_intensity: authored.sun_intensity,
        ambient_intensity: authored.ambient_intensity,
        sky_distance: authored.sky_distance,
        noise_amount: authored.noise_amount,
        noise_scale: authored.noise_scale,
        noise_distance: authored.noise_distance,
        noise_steps: authored.noise_steps,
        noise_octaves: 1,
        noise_seed: authored.noise_seed,
        wind: authored.wind,
        froxels: Some(FroxelSettings::default()),
    }
}

/// The native form of an extracted volume.
fn volume(instance: &FogVolumeInstance3D) -> Result<FogVolume> {
    let authored = &instance.volume;
    Ok(FogVolume {
        shape: match authored.shape {
            FogVolumeShape3D::Sphere { .. } => FogVolumeShape::Ellipsoid,
            _ => FogVolumeShape::Box,
        },
        world_from_unit: instance.world_from_unit()?,
        density: authored.density,
        albedo: authored.albedo,
        softness: authored.softness,
    })
}

/// The fog of the view: the camera's, or clear air with the default lighting when
/// only volumes are authored.
fn authored_fog(frame: &SceneRenderFrame, camera: Option<Fog3D>) -> Option<Fog3D> {
    camera.or_else(|| {
        (!frame.fog_volumes.is_empty()).then(|| Fog3D {
            density: 0.0,
            ..Default::default()
        })
    })
}

/// Turn `engine.fog` on for a frame with fog volumes, unless the camera's
/// `render_features` say otherwise.
pub(super) fn enable_volumes(frame: &SceneRenderFrame, view: &mut ViewData) {
    if !frame.fog_volumes.is_empty() {
        view.features.0.entry(FOG_FEATURE.into()).or_insert(true);
    }
}

/// Whether the view's camera is below a water surface that the underwater pass
/// fogs. The air fog then exists only beyond the surface: the water's own fog owns the
/// medium in front of it, so no pixel is fogged twice. Uses the same test as `world.water.underwater`.
pub(super) fn submerged(view: &ViewData, world: Option<&World>) -> bool {
    if view
        .features
        .get(engine_world_render::names::WATER_UNDERWATER)
        == Some(false)
    {
        return false;
    }
    let Some(world) = world else { return false };
    world.get_resource::<WaterRenderSet>().is_some_and(|set| {
        engine_world_render::water::camera_underwater_with_effects(
            set,
            world.get_resource::<WaterEffectsSet>(),
            view.camera_position(),
        )
        .is_some()
    })
}

/// Store (or clear) this view's fog and its volumes. The camera position is absolute:
/// the applied floating origin plus the origin-relative camera, summed in `f64`;
/// the wind reads the scene clock of the frame, never the wall clock.
/// `view.features` must already hold the camera's effective overrides.
pub(super) fn prepare(
    controls: &FogControls,
    frame: &SceneRenderFrame,
    view: &ViewData,
    world: Option<&World>,
) -> Result<()> {
    let instance = frame.camera3d.as_ref().context("a fog needs a Camera3D")?;
    let camera = &instance.camera;
    camera.validate().context("validating the authored fog")?;
    let enabled = view.features.get(FOG_FEATURE) != Some(false);
    let Some(authored) = authored_fog(frame, camera.fog).filter(|_| enabled) else {
        return Ok(controls.set(view.id, None)?);
    };
    let [x, y, z, _] = instance.world[3];
    let position = absolute_position(frame.applied_origin, [x, y, z]);
    let fog = FogFrame::new(settings(&authored), position, frame.scene_time)?;
    let volumes = frame
        .fog_volumes
        .iter()
        .map(volume)
        .collect::<Result<Vec<_>>>()?;
    if submerged(view, world) {
        controls.set_submerged(view.id, fog, volumes)?;
    } else {
        controls.set_with_volumes(view.id, fog, volumes)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_project::{
        Camera2D,
        rendering3d::{Camera3D, CameraInstance3D},
        runtime::RenderFrame,
        world::water::WaterRenderItem,
    };
    use engine_render_pipeline::{FeatureOverrides, ViewId};
    use glam::{Mat4, Vec3};

    fn frame_at(camera: Camera3D, position: Vec3, origin: [f64; 3], time: f64) -> SceneRenderFrame {
        let mut frame = SceneRenderFrame::from(RenderFrame {
            camera: Camera2D::default(),
            draws: vec![],
        });
        frame.camera3d = Some(CameraInstance3D {
            camera,
            world: Mat4::from_translation(position).to_cols_array_2d(),
        });
        frame.applied_origin = origin;
        frame.scene_time = time;
        frame
    }

    fn view(id: u64, camera: &Camera3D, position: Vec3) -> ViewData {
        let mut view = ViewData::new(
            ViewId(id),
            Mat4::from_translation(position),
            glam::camera::rh::proj::directx::perspective(1.0, 1.0, 0.1, 10.0),
            [8, 8],
            [8, 8],
        )
        .unwrap();
        view.features = FeatureOverrides(camera.effective_render_features());
        view
    }

    fn fogged_camera() -> Camera3D {
        Camera3D {
            fog: Some(Fog3D {
                density: 0.02,
                wind: [1.0, 0.0, 2.0],
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn position_sums_the_applied_origin_in_f64_and_time_is_the_scene_clock() {
        let controls = FogControls::default();
        let camera = fogged_camera();
        let at = Vec3::new(3.0, 2.5, 4.0);
        let v = view(5, &camera, at);
        let read = |controls: &FogControls| controls.get(v.id).unwrap().unwrap();
        prepare(
            &controls,
            &frame_at(camera.clone(), at, [10.0, 2000.0, -20.0], 12.5),
            &v,
            None,
        )
        .unwrap();
        let frame = read(&controls);
        assert_eq!(frame.camera_position, [13.0, 2002.5, -16.0]);
        assert_eq!(frame.time, 12.5, "the frame's scene clock, not the wall");
        assert_eq!(frame.settings.density, 0.02);
        assert_eq!(frame.settings.wind, [1.0, 0.0, 2.0]);
        assert_eq!(frame.settings.froxels, Some(FroxelSettings::default()));
        // A far origin keeps sub-metre precision an f32 sum would lose.
        prepare(
            &controls,
            &frame_at(
                camera.clone(),
                Vec3::new(1.5, 1.5, 1.5),
                [1.0e9, 0.0, 0.0],
                0.0,
            ),
            &v,
            None,
        )
        .unwrap();
        assert!((read(&controls).camera_position[0] - 1_000_000_001.5).abs() < 1e-6);
    }

    #[test]
    fn absent_settings_and_the_disabled_feature_clear_the_view() {
        let controls = FogControls::default();
        let camera = fogged_camera();
        let frame = frame_at(camera.clone(), Vec3::ZERO, [0.0; 3], 0.0);
        let on = view(6, &camera, Vec3::ZERO);
        prepare(&controls, &frame, &on, None).unwrap();
        assert!(controls.get(on.id).unwrap().is_some());

        let mut off = camera.clone();
        off.render_features.insert(FOG_FEATURE.into(), false);
        prepare(&controls, &frame, &view(6, &off, Vec3::ZERO), None).unwrap();
        assert!(controls.get(on.id).unwrap().is_none());
        prepare(&controls, &frame, &on, None).unwrap();
        assert!(controls.get(on.id).unwrap().is_some());
        let plain = frame_at(Default::default(), Vec3::ZERO, [0.0; 3], 0.0);
        prepare(
            &controls,
            &plain,
            &view(6, &Default::default(), Vec3::ZERO),
            None,
        )
        .unwrap();
        assert!(controls.get(on.id).unwrap().is_none());
    }

    #[test]
    fn invalid_authored_settings_fail_before_any_gpu_work() {
        let controls = FogControls::default();
        let camera = Camera3D {
            fog: Some(Fog3D {
                anisotropy: 1.5,
                ..Default::default()
            }),
            ..Default::default()
        };
        let frame = frame_at(camera.clone(), Vec3::ZERO, [0.0; 3], 0.0);
        assert!(prepare(&controls, &frame, &view(7, &camera, Vec3::ZERO), None).is_err());
        assert_eq!(controls.view_count(), 0);
    }

    fn mist(shape: FogVolumeShape3D) -> FogVolumeInstance3D {
        FogVolumeInstance3D {
            id: "mist".into(),
            volume: engine_project::rendering3d::FogVolume {
                shape,
                density: 0.4,
                softness: 0.0,
                ..Default::default()
            },
            world: Mat4::from_translation(Vec3::new(0.0, 1.0, -5.0)).to_cols_array_2d(),
        }
    }

    #[test]
    fn volumes_turn_the_fog_on_without_a_camera_fog_and_keep_the_air_clear() {
        let controls = FogControls::default();
        let camera = Camera3D::default();
        let mut frame = frame_at(camera.clone(), Vec3::ZERO, [0.0; 3], 0.0);
        let mut plain = view(9, &camera, Vec3::ZERO);
        // Without volumes nothing changes.
        enable_volumes(&frame, &mut plain);
        assert_eq!(plain.features.get(FOG_FEATURE), None);
        prepare(&controls, &frame, &plain, None).unwrap();
        assert_eq!(controls.view_count(), 0);

        frame.fog_volumes = vec![
            mist(FogVolumeShape3D::Box {
                size: [4.0, 2.0, 6.0],
            }),
            mist(FogVolumeShape3D::Sphere { radius: 3.0 }),
        ];
        let mut misty = view(9, &camera, Vec3::ZERO);
        enable_volumes(&frame, &mut misty);
        assert_eq!(misty.features.get(FOG_FEATURE), Some(true));
        prepare(&controls, &frame, &misty, None).unwrap();
        assert_eq!(
            controls.get(misty.id).unwrap().unwrap().settings.density,
            0.0
        );
        let native = controls.volumes(misty.id).unwrap();
        assert_eq!(native[0].shape, FogVolumeShape::Box);
        assert_eq!(native[1].shape, FogVolumeShape::Ellipsoid);
        assert_eq!(native[0].density, 0.4);
        let corner = native[0].world_from_unit.transform_point3(Vec3::ONE);
        assert_eq!(corner, Vec3::new(2.0, 2.0, -2.0));

        // The camera's own fog keeps its settings next to the volumes.
        let fogged = fogged_camera();
        frame.camera3d.as_mut().unwrap().camera = fogged.clone();
        prepare(&controls, &frame, &view(9, &fogged, Vec3::ZERO), None).unwrap();
        assert_eq!(
            controls.get(misty.id).unwrap().unwrap().settings.density,
            0.02
        );
        assert_eq!(controls.volumes(misty.id).unwrap().len(), 2);

        // Turned off by the camera, the volumes go too.
        let mut off = camera.clone();
        off.render_features.insert(FOG_FEATURE.into(), false);
        let mut disabled = view(9, &off, Vec3::ZERO);
        enable_volumes(&frame, &mut disabled);
        assert_eq!(disabled.features.get(FOG_FEATURE), Some(false));
        prepare(&controls, &frame, &disabled, None).unwrap();
        assert_eq!(controls.view_count(), 0);
    }

    #[test]
    fn a_submerged_camera_keeps_the_fog_beyond_the_surface() {
        let controls = FogControls::default();
        let camera = fogged_camera();
        let mut world = World::new();
        world.insert_resource(lake());
        let at = Vec3::new(0.0, -3.0, 0.0);
        let frame = frame_at(camera.clone(), at, [0.0; 3], 0.0);
        let below = view(10, &camera, at);
        prepare(&controls, &frame, &below, Some(&world)).unwrap();
        assert!(controls.get(below.id).unwrap().is_none());
        let beyond = controls.submerged(below.id).unwrap().unwrap();
        assert_eq!(beyond.settings.density, 0.02);
    }

    #[test]
    fn crests_troughs_and_hulls_select_the_same_medium_for_fog_and_clouds() {
        use engine_render_pipeline::clouds::CloudControls;
        use engine_water::{
            Deformer, ExclusionBox, InteractionField, InteractionSettings, WaterEffects,
        };
        use std::sync::Arc;

        let mut world = World::new();
        world.insert_resource(lake());
        let mut camera = fogged_camera();
        camera.clouds = Some(Default::default());
        let v = view(11, &camera, Vec3::ZERO);
        let frame = frame_at(camera, Vec3::ZERO, [0.0; 3], 0.0);
        let clouds = CloudControls::default();
        let fog = FogControls::default();
        for (amplitude, dry, wet) in [(1.0, false, true), (-1.0, false, false), (1.0, true, false)]
        {
            let field = InteractionField::new(InteractionSettings {
                enabled: true,
                size: [16.0; 2],
                resolution: 32,
                deformers: vec![Deformer {
                    amplitude,
                    half_extent: [4.0; 2],
                    ..Default::default()
                }],
                ..Default::default()
            })
            .unwrap();
            let mut effects = WaterEffects {
                interaction: Some(field.frame()),
                ..Default::default()
            };
            if dry {
                effects.exclusions.push(ExclusionBox {
                    box_from_water: Mat4::IDENTITY,
                    half_extent: Vec3::splat(2.0),
                });
            }
            let mut set = WaterEffectsSet::default();
            set.bodies.insert("lake".into(), Arc::new(effects));
            world.insert_resource(set);
            prepare(&fog, &frame, &v, Some(&world)).unwrap();
            super::super::clouds::prepare(&clouds, &frame, &v, Some(&world)).unwrap();
            assert_eq!(fog.submerged(v.id).unwrap().is_some(), wet);
            assert_eq!(fog.get(v.id).unwrap().is_none(), wet);
            assert_eq!(clouds.get(v.id).unwrap().is_none(), wet);
        }
    }

    #[test]
    fn river_crests_and_troughs_switch_both_air_and_clouds() {
        use engine_render_pipeline::clouds::CloudControls;
        use engine_water::{
            GerstnerSet, GerstnerWave, RiverSettings, RiverSpline, WaterShape, Waves,
        };
        use std::sync::Arc;

        let mut world = World::new();
        let mut camera = fogged_camera();
        camera.clouds = Some(Default::default());
        let eye = Vec3::Y * 0.1;
        let v = view(13, &camera, eye);
        let frame = frame_at(camera, eye, [0.0; 3], 0.0);
        let clouds = CloudControls::default();
        let fog = FogControls::default();
        let ribbon = Arc::new(
            RiverSpline::new(&RiverSettings {
                points: vec![[0.0, 0.0, -12.0], [0.0, 0.0, 12.0]],
                ..Default::default()
            })
            .unwrap(),
        );
        for crest in [true, false] {
            let phase = std::f32::consts::FRAC_PI_2;
            let waves = GerstnerSet::deep(&[GerstnerWave {
                wavelength: 32.0,
                amplitude: 0.5,
                steepness: 0.0,
                phase: if crest { phase } else { -phase },
                ..Default::default()
            }])
            .unwrap();
            let mut set = lake();
            set.items[0].kind = engine_project::world::water::WaterKind::River;
            let surface = Arc::make_mut(&mut set.items[0].surface);
            surface.shape = WaterShape::River(ribbon.clone());
            surface.waves = Waves::Gerstner(Arc::new(waves));
            world.insert_resource(set);
            prepare(&fog, &frame, &v, Some(&world)).unwrap();
            super::super::clouds::prepare(&clouds, &frame, &v, Some(&world)).unwrap();
            assert_eq!(fog.submerged(v.id).unwrap().is_some(), crest);
            assert_eq!(fog.get(v.id).unwrap().is_none(), crest);
            assert_eq!(clouds.get(v.id).unwrap().is_none(), crest);
        }
    }

    /// A flat lake whose surface is the plane `y = 0`, 1 km across.
    fn lake() -> WaterRenderSet {
        use engine_water::{ShorelineSettings, WaterOptics, WaterShape, WaterSurface, Waves};
        let surface = WaterSurface {
            shape: WaterShape::Lake {
                half_extent: glam::Vec2::splat(500.0),
            },
            waves: Waves::Flat,
            optics: WaterOptics::default(),
            shoreline: ShorelineSettings::default(),
            time: 0.0,
        };
        WaterRenderSet {
            items: vec![WaterRenderItem {
                owner: bevy_ecs::entity::Entity::PLACEHOLDER,
                id: "lake".into(),
                kind: engine_project::world::water::WaterKind::Lake,
                surface: std::sync::Arc::new(surface),
                world_from_local: Mat4::IDENTITY.to_cols_array_2d(),
                half_extent: [500.0, 500.0],
                grid_resolution: 8,
                cast_shadows: false,
                shore: None,
                revision: 1,
            }],
            time: 0.0,
        }
    }

    #[test]
    fn a_submerged_camera_gets_no_air_fog() {
        let controls = FogControls::default();
        let camera = fogged_camera();
        let mut world = World::new();
        world.insert_resource(lake());
        let frame = frame_at(camera.clone(), Vec3::new(0.0, -3.0, 0.0), [0.0; 3], 0.0);
        let below = view(8, &camera, Vec3::new(0.0, -3.0, 0.0));
        let above = view(8, &camera, Vec3::new(0.0, 4.0, 0.0));
        // Under the surface: the water's fog owns the medium.
        prepare(&controls, &frame, &below, Some(&world)).unwrap();
        assert!(controls.get(below.id).unwrap().is_none(), "no double fog");
        // Above it the fog applies, and so it does without any water.
        prepare(&controls, &frame, &above, Some(&world)).unwrap();
        assert!(controls.get(above.id).unwrap().is_some());
        prepare(&controls, &frame, &below, None).unwrap();
        assert!(controls.get(below.id).unwrap().is_some());
        // The water pass disabled in the view: nothing else fogs, so the air
        // fog stays.
        let mut no_water_fog = camera.clone();
        no_water_fog
            .render_features
            .insert(engine_world_render::names::WATER_UNDERWATER.into(), false);
        let submerged_without_pass = view(8, &no_water_fog, Vec3::new(0.0, -3.0, 0.0));
        prepare(&controls, &frame, &submerged_without_pass, Some(&world)).unwrap();
        assert!(controls.get(below.id).unwrap().is_some());
    }
}
