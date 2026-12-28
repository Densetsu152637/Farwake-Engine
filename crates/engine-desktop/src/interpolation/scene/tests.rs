use super::*;
use crate::InterpolatePosition;
use engine_project::{
    Camera2D, Transform,
    content::{Mesh, sprite_quad},
    rendering3d::{CameraInstance3D, MeshDraw3D, MeshMaterial, Projection3D},
};
use glam::Mat4;
use std::sync::Arc;

fn geometry() -> Arc<Mesh> {
    let texture = engine_project::content::Texture {
        width: 1,
        height: 1,
        pixels: vec![255; 4],
    };
    Arc::new(
        sprite_quad(
            [0.0; 3],
            [1.0; 2],
            [0.5; 2],
            [0, 0, 1, 1],
            &texture,
            [1.0; 4],
        )
        .unwrap(),
    )
}

fn pose(x: f32, angle: f32) -> Matrix {
    Mat4::from_rotation_translation(
        glam::Quat::from_rotation_y(angle),
        glam::Vec3::new(x, 0.0, 0.0),
    )
    .to_cols_array_2d()
}

fn scene(camera: Matrix, meshes: &[(&str, Matrix)]) -> SceneRenderFrame {
    let mut scene = SceneRenderFrame::from(RenderFrame {
        camera: Camera2D::default(),
        draws: vec![],
    });
    scene.camera3d = Some(CameraInstance3D {
        camera: Camera3D::default(),
        world: camera,
    });
    scene.meshes = meshes
        .iter()
        .map(|(id, model)| MeshDraw3D {
            id: (*id).into(),
            mesh: geometry(),
            texture: None,
            metallic_roughness_texture: None,
            normal_texture: None,
            emissive_texture: None,
            occlusion_texture: None,
            model: *model,
            material: MeshMaterial::default().into(),
            shader: None,
            lightmap: None,
        })
        .collect();
    scene
}

fn x(matrix: &Matrix) -> f32 {
    matrix[3][0]
}

fn yaw(matrix: &Matrix) -> f32 {
    matrix[2][0].atan2(matrix[2][2])
}

fn model(scene: &SceneRenderFrame, id: &str) -> Matrix {
    scene
        .meshes
        .iter()
        .find(|draw| draw.id == id)
        .unwrap()
        .model
}

fn eye(scene: &SceneRenderFrame) -> Matrix {
    scene.camera3d.as_ref().unwrap().world
}

fn history(world: &World, frames: [SceneRenderFrame; 2]) -> FrameHistory {
    let mut history = FrameHistory::default();
    for frame in frames {
        history.record_scene(frame, 0, world).unwrap();
    }
    history
}

#[test]
fn a_translating_sheared_pose_keeps_its_basis_and_snaps_changes() {
    let shear = |scale| {
        (Mat4::from_scale(glam::vec3(scale, 1.0, 1.0))
            * Mat4::from_rotation_z(std::f32::consts::FRAC_PI_4))
        .to_cols_array_2d()
    };
    let world = World::new();
    let start = shear(2.0);
    let mut end = start;
    end[3][0] = 1.0;
    let mut history = history(
        &world,
        [scene(start, &[("a", start)]), scene(end, &[("a", end)])],
    );
    for alpha in [0.0, 0.5, 1.0] {
        let (shown, cut) = history.compose(alpha).unwrap();
        let mut expected = start;
        expected[3][0] = alpha as f32;
        assert!(!cut);
        assert_eq!(model(&shown, "a"), expected);
        assert_eq!(eye(&shown), expected);
    }
    let changed = shear(3.0);
    history
        .record_scene(scene(end, &[("a", changed)]), 0, &world)
        .unwrap();
    assert_eq!(model(&history.compose(0.5).unwrap().0, "a"), changed);

    let mut far = end;
    far[3][0] += TELEPORT_UNITS_3D + 1.0;
    history.record_scene(scene(far, &[]), 0, &world).unwrap();
    assert!(history.compose(0.5).unwrap().1);
}

#[test]
fn camera_cuts_survive_pause_and_resume_once_each() {
    let mut world = World::new();
    let first = world.spawn(Camera3D::default()).id();
    let mut history = FrameHistory::default();
    history
        .record_scene(scene(pose(0.0, 0.0), &[]), 0, &world)
        .unwrap();
    world.insert_resource(InterpolationPaused);
    world.despawn(first);
    world.spawn(Camera3D::default());
    history
        .record_scene(scene(pose(1.0, 0.0), &[]), 0, &world)
        .unwrap();
    let (shown, cut) = history.compose(0.5).unwrap();
    assert_eq!(eye(&shown), pose(1.0, 0.0));
    assert!(cut);
    assert!(!history.compose(0.5).unwrap().1);

    world.remove_resource::<InterpolationPaused>();
    let mut resumed = scene(pose(2.0, 0.0), &[]);
    resumed.camera3d.as_mut().unwrap().camera.projection = Projection3D::Orthographic {
        height: 10.0,
        near: 0.1,
        far: 100.0,
    };
    history.record_scene(resumed, 0, &world).unwrap();
    let (shown, cut) = history.compose(0.5).unwrap();
    assert_eq!(eye(&shown), pose(2.0, 0.0));
    assert!(cut);
    assert!(!history.compose(0.5).unwrap().1);
}

#[test]
fn a_first_visible_mesh_snaps_its_track_without_resetting_other_tracks() {
    let mut world = World::new();
    let entities = ["a", "independent"].map(|id| {
        world
            .spawn((
                InterpolatePosition::default(),
                Transform::default(),
                AuthoredId {
                    id: id.into(),
                    name: id.into(),
                },
            ))
            .id()
    });
    let mut history = FrameHistory::default();
    history
        .record_scene(scene(pose(0.0, 0.0), &[]), 0, &world)
        .unwrap();
    let far = TELEPORT_UNITS_3D + 1.0;
    for entity in entities {
        world.get_mut::<Transform>(entity).unwrap().position[0] = far;
    }
    let mut frame = scene(pose(0.0, 0.0), &[("a", pose(far, 0.0))]);
    frame.sprites.camera.logical_size = [1000, 1000];
    frame.sprites.camera.pixels_per_unit = 1.0;
    history.record_scene(frame, 0, &world).unwrap();
    let (mut shown, _) = history.compose(0.5).unwrap();
    history.present(&mut shown, 0.5, &mut world);
    let motion = world.resource::<engine_render_pipeline::PresentationInterpolation>();
    assert_eq!(motion.position("independent"), Some([far * 0.5, 0.0, 0.0]));
    assert_eq!(motion.position("a"), Some([far, 0.0, 0.0]));
    assert_eq!(model(&shown, "a"), pose(far, 0.0));
}

#[test]
fn camera_and_meshes_blend_translation_and_rotation_between_two_ticks() {
    let world = World::new();
    let mut history = history(
        &world,
        [
            scene(pose(0.0, 0.0), &[("a", pose(0.0, 0.0))]),
            scene(
                pose(2.0, 0.4),
                &[("a", pose(4.0, 1.0)), ("new", pose(3.0, 0.0))],
            ),
        ],
    );
    for alpha in [0.25, 0.75] {
        let (shown, cut) = history.compose(alpha).unwrap();
        let a = alpha as f32;
        assert!(!cut);
        assert!((x(&eye(&shown)) - 2.0 * a).abs() < 1e-4);
        assert!((yaw(&eye(&shown)) - 0.4 * a).abs() < 1e-4);
        assert!((x(&model(&shown, "a")) - 4.0 * a).abs() < 1e-4);
        assert!((yaw(&model(&shown, "a")) - a).abs() < 1e-4);
        assert_eq!(model(&shown, "new"), pose(3.0, 0.0));
    }
    let (last, _) = history.compose(1.0).unwrap();
    assert_eq!(eye(&last), pose(2.0, 0.4));
    assert_eq!(model(&last, "a"), pose(4.0, 1.0));
}

#[test]
fn a_3d_teleport_snaps_and_a_camera_cut_is_reported_once() {
    let world = World::new();
    let far = TELEPORT_UNITS_3D + 1.0;
    let mut history = history(
        &world,
        [
            scene(
                pose(0.0, 0.0),
                &[("far", pose(0.0, 0.0)), ("turn", pose(0.0, 0.0))],
            ),
            scene(
                pose(far, 0.0),
                &[("far", pose(far, 0.0)), ("turn", pose(1.0, 2.0))],
            ),
        ],
    );
    let (shown, cut) = history.compose(0.5).unwrap();
    assert!(cut);
    assert_eq!(eye(&shown), pose(far, 0.0));
    assert_eq!(model(&shown, "far"), pose(far, 0.0));
    assert_eq!(model(&shown, "turn"), pose(1.0, 2.0));
    assert!(!history.compose(0.75).unwrap().1);
}

#[test]
fn another_active_camera_or_projection_kind_cuts() {
    let mut world = World::new();
    let first = world.spawn(Camera3D::default()).id();
    let mut history = FrameHistory::default();
    history
        .record_scene(scene(pose(0.0, 0.0), &[]), 0, &world)
        .unwrap();
    world.despawn(first);
    world.spawn(Camera3D::default());
    history
        .record_scene(scene(pose(1.0, 0.0), &[]), 0, &world)
        .unwrap();
    let (shown, cut) = history.compose(0.5).unwrap();
    assert!(cut);
    assert_eq!(eye(&shown), pose(1.0, 0.0));

    let mut orthographic = scene(pose(2.0, 0.0), &[]);
    orthographic.camera3d.as_mut().unwrap().camera.projection = Projection3D::Orthographic {
        height: 10.0,
        near: 0.1,
        far: 100.0,
    };
    history.record_scene(orthographic, 0, &world).unwrap();
    let (shown, cut) = history.compose(0.5).unwrap();
    assert!(cut);
    assert_eq!(eye(&shown), pose(2.0, 0.0));
}

#[test]
fn a_scene_transition_or_pause_shows_the_current_3d_pose() {
    let frames = || {
        [
            scene(pose(0.0, 0.0), &[("a", pose(0.0, 0.0))]),
            scene(pose(2.0, 0.0), &[("a", pose(2.0, 0.0))]),
        ]
    };
    let mut world = World::new();
    let [first, second] = frames();
    let mut history = FrameHistory::default();
    history.record_scene(first, 0, &world).unwrap();
    history.record_scene(second, 1, &world).unwrap();
    let (shown, _) = history.compose(0.5).unwrap();
    assert_eq!(model(&shown, "a"), pose(2.0, 0.0));
    assert_eq!(eye(&shown), pose(2.0, 0.0));

    let [first, second] = frames();
    let mut history = FrameHistory::default();
    history.record_scene(first, 0, &world).unwrap();
    world.insert_resource(InterpolationPaused);
    history.record_scene(second, 0, &world).unwrap();
    let (shown, _) = history.compose(0.5).unwrap();
    assert_eq!(model(&shown, "a"), pose(2.0, 0.0));
    assert_eq!(eye(&shown), pose(2.0, 0.0));
}

#[test]
fn a_bumped_interpolation_revision_snaps_the_whole_mesh_pose() {
    let mut world = World::new();
    let entity = world
        .spawn((
            AuthoredId {
                id: "a".into(),
                name: "A".into(),
            },
            Transform::default(),
            InterpolatePosition::default(),
        ))
        .id();
    let mut history = FrameHistory::default();
    history
        .record_scene(scene(pose(0.0, 0.0), &[("a", pose(0.0, 0.0))]), 0, &world)
        .unwrap();
    world
        .get_mut::<InterpolatePosition>(entity)
        .unwrap()
        .revision += 1;
    history
        .record_scene(scene(pose(0.0, 0.0), &[("a", pose(1.0, 1.0))]), 0, &world)
        .unwrap();
    let (shown, _) = history.compose(0.5).unwrap();
    assert_eq!(model(&shown, "a"), pose(1.0, 1.0));
}

#[test]
fn a_tracked_mesh_that_teleports_in_3d_is_not_blended_by_its_track() {
    let far = TELEPORT_UNITS_3D + 1.0;
    let mut world = World::new();
    let entity = world
        .spawn((
            InterpolatePosition::default(),
            Transform::default(),
            AuthoredId {
                id: "a".into(),
                name: "a".into(),
            },
        ))
        .id();
    let frame = |at: f32| {
        let mut frame = scene(pose(0.0, 0.0), &[("a", pose(at, 0.0))]);
        // A 2D view so wide that the tracks alone would blend this move.
        frame.sprites.camera.logical_size = [1000, 1000];
        frame.sprites.camera.pixels_per_unit = 1.0;
        frame
    };
    let mut history = FrameHistory::default();
    history.record_scene(frame(0.0), 0, &world).unwrap();
    world.get_mut::<Transform>(entity).unwrap().position[0] = far;
    history.record_scene(frame(far), 0, &world).unwrap();
    let (mut shown, _) = history.compose(0.5).unwrap();
    history.present(&mut shown, 0.5, &mut world);
    assert_eq!(x(&model(&shown, "a")), far);
}

#[test]
fn moves_across_several_ticks_between_kept_frames_do_not_cut() {
    let mut world = World::new();
    let mut history = FrameHistory::default();
    // A slow redraw records the frame three ticks after the one before it.
    for (tick, at) in [(1, 0.0), (4, 9.0)] {
        world.insert_resource(Time {
            tick,
            ..Time::default()
        });
        history
            .record_scene(scene(pose(at, 0.0), &[("a", pose(at, 0.0))]), 0, &world)
            .unwrap();
    }
    let (shown, cut) = history.compose(0.5).unwrap();
    assert!(!cut, "3 units per tick is not a camera cut");
    assert_eq!(x(&eye(&shown)), 4.5);
    assert_eq!(x(&model(&shown, "a")), 4.5);
}
