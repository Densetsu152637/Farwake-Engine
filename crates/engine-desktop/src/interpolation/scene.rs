//! The 3D part of presentation: the scene frames of the last two ticks, and the camera and
//! mesh poses blended between them.
//!
//! A redraw without a tick reuses the kept frame instead of extracting the scene again. The
//! kept frame is replaced when its [`Stamp`] no longer matches the runtime (scene revision,
//! floating origin, pause, upscaler or frame generation override) or after
//! [`FrameHistory::invalidate_scene`] (window resize or resume).
//!
//! Snapping rules in 3D, besides the ones shared with sprites (first frame, scene transition,
//! origin change, pause, a requested history reset, a bumped `InterpolatePosition::revision`):
//!
//! * a pose that moves more than [`TELEPORT_UNITS_3D`] world units or turns more than a
//!   quarter turn per tick is a teleport: both limits scale with the ticks between the two
//!   kept frames, and a teleported mesh also loses its `InterpolatePosition` history;
//! * the camera also cuts when another entity becomes the active camera or the kind of its
//!   projection changes; a camera cut also discards the temporal history once;
//! * a draw with no previous draw of the same ID, or with a degenerate or mirrored change of
//!   its matrix, shows the current tick.
//!
//! Renderers derive motion vectors from the poses of consecutive presented frames, so they
//! follow the blended poses. Lights and everything else stay at the tick's values.

use super::{FrameHistory, InterpolationPaused};
use bevy_ecs::prelude::{Entity, World};
use engine_core::Time;
use engine_project::{
    rendering3d::{
        Camera3D, FrameGenerationControl, FrameGenerationSettings, SceneRenderFrame,
        UpscalerControl, UpscalerSettings,
    },
    runtime::{AuthoredId, RenderFrame},
    world::coordinates::render_origin,
};
use glam::Mat4;
use std::collections::HashMap;

/// A one-tick 3D move larger than this many world units is a teleport.
pub(super) const TELEPORT_UNITS_3D: f32 = 8.0;
/// A one-tick turn larger than this many radians is a teleport.
const TELEPORT_RADIANS: f32 = std::f32::consts::FRAC_PI_2;

type Matrix = [[f32; 4]; 4];

/// The state outside the tick that a kept scene frame depends on.
#[derive(Clone, Debug, PartialEq)]
struct Stamp {
    revision: u64,
    origin: [f64; 3],
    paused: bool,
    upscaler: Option<UpscalerSettings>,
    frame_generation: Option<FrameGenerationSettings>,
}

impl Stamp {
    fn of(world: &World, revision: u64) -> Self {
        Self {
            revision,
            origin: render_origin(world),
            paused: world.contains_resource::<InterpolationPaused>(),
            upscaler: world
                .get_resource::<UpscalerControl>()
                .and_then(|control| control.override_settings),
            frame_generation: world
                .get_resource::<FrameGenerationControl>()
                .and_then(|control| control.override_settings),
        }
    }

    /// Whether poses may blend from a frame stamped `self` to one stamped `next`.
    fn continues(&self, next: &Self) -> bool {
        self.revision == next.revision && self.origin == next.origin && !self.paused && !next.paused
    }
}

#[derive(Debug)]
struct Sample {
    frame: SceneRenderFrame,
    camera: Option<Entity>,
    stamp: Stamp,
    /// The simulation tick the frame was extracted after.
    tick: u64,
}

impl Sample {
    /// The ticks from `previous` to `self`, at least the one a teleport limit is stated for.
    fn ticks_since(&self, previous: &Self) -> u64 {
        self.tick.saturating_sub(previous.tick).max(1)
    }
}

fn tick_of(world: &World) -> u64 {
    world.get_resource::<Time>().map_or(0, |time| time.tick)
}

/// The last two tick scene frames.
#[derive(Debug, Default)]
pub(super) struct SceneHistory {
    previous: Option<Sample>,
    current: Option<Sample>,
    stale: bool,
    camera_cut: bool,
}

impl SceneHistory {
    pub(super) fn drop_previous(&mut self) {
        self.previous = None;
    }
}

/// The entity extraction draws from: the first active camera in stable authored-ID order.
fn active_camera(world: &World) -> Option<Entity> {
    let mut query = world.try_query::<(Entity, &Camera3D)>()?;
    let first = query
        .iter(world)
        .filter(|(_, camera)| camera.active)
        .map(|(entity, _)| {
            let key = world
                .get::<AuthoredId>(entity)
                .map_or_else(|| entity.to_bits().to_string(), |id| id.id.clone());
            (key, entity)
        })
        .min();
    first.map(|(_, entity)| entity)
}

/// The scale, rotation and translation of a matrix that can be blended; `None` for a
/// degenerate or non-finite one.
fn decompose(matrix: &Matrix) -> Option<(f32, glam::Vec3, glam::Quat, glam::Vec3)> {
    let matrix = Mat4::from_cols_array_2d(matrix);
    let determinant = matrix.determinant();
    if !matrix.is_finite() || !determinant.is_finite() || determinant == 0.0 {
        return None;
    }
    let (scale, rotation, translation) = matrix.to_scale_rotation_translation();
    Some((determinant.signum(), scale, rotation, translation))
}

/// The pose `alpha` of the way from `previous` to `current`; `None` keeps `current`, because
/// nothing moved or the change is not a smooth move.
fn blend_pose(previous: &Matrix, current: &Matrix, alpha: f32, ticks: u64) -> Option<Matrix> {
    if previous == current {
        return None;
    }
    let (old_sign, old_scale, old_rotation, old_translation) = decompose(previous)?;
    let (sign, scale, rotation, translation) = decompose(current)?;
    if old_sign != sign || is_teleport(previous, current, ticks) {
        return None;
    }
    Some(
        Mat4::from_scale_rotation_translation(
            old_scale.lerp(scale, alpha),
            old_rotation.slerp(rotation, alpha),
            old_translation.lerp(translation, alpha),
        )
        .to_cols_array_2d(),
    )
}

/// Whether the change over `ticks` ticks is too large to be a move.
fn is_teleport(previous: &Matrix, current: &Matrix, ticks: u64) -> bool {
    let (Some((_, _, old_rotation, old_translation)), Some((_, _, rotation, translation))) =
        (decompose(previous), decompose(current))
    else {
        return false;
    };
    let ticks = ticks as f32;
    old_translation.distance(translation) > TELEPORT_UNITS_3D * ticks
        || old_rotation.angle_between(rotation) > TELEPORT_RADIANS * ticks
}

/// Whether the view cannot move smoothly from `previous` to `current`.
fn is_camera_cut(previous: &Sample, current: &Sample) -> bool {
    let (Some(old), Some(new)) = (&previous.frame.camera3d, &current.frame.camera3d) else {
        return previous.frame.camera3d.is_some() != current.frame.camera3d.is_some();
    };
    previous.camera != current.camera
        || std::mem::discriminant(&old.camera.projection)
            != std::mem::discriminant(&new.camera.projection)
        || is_teleport(&old.world, &new.world, current.ticks_since(previous))
}

impl FrameHistory {
    /// Record the scene frame extracted after a tick, and its sprites for the 2D blend.
    pub(crate) fn record_scene(
        &mut self,
        scene: SceneRenderFrame,
        revision: u64,
        world: &World,
    ) -> anyhow::Result<()> {
        self.record(scene.sprites.clone(), revision, world)?;
        let sample = Sample {
            frame: scene,
            camera: active_camera(world),
            stamp: Stamp::of(world, revision),
            tick: tick_of(world),
        };
        let previous = self
            .scenes
            .current
            .take()
            .filter(|old| old.stamp.continues(&sample.stamp));
        if let Some(old) = &previous {
            self.scenes.camera_cut |= is_camera_cut(old, &sample);
            // A tracked mesh that teleported would otherwise still blend its translation,
            // because the tracks measure jumps against the 2D camera.
            let ticks = sample.ticks_since(old);
            let before: HashMap<&str, &Matrix> = old
                .frame
                .meshes
                .iter()
                .map(|draw| (draw.id.as_str(), &draw.model))
                .collect();
            for draw in &sample.frame.meshes {
                if before
                    .get(draw.id.as_str())
                    .is_some_and(|model| is_teleport(model, &draw.model, ticks))
                {
                    self.snap_track(&draw.id);
                }
            }
        }
        self.scenes.previous = previous;
        self.scenes.current = Some(sample);
        self.scenes.stale = false;
        Ok(())
    }

    /// Record a tick of which only the sprites were extracted (nothing can be shown).
    pub(crate) fn record_sprites(
        &mut self,
        frame: RenderFrame,
        revision: u64,
        world: &World,
    ) -> anyhow::Result<()> {
        self.scenes.previous = None;
        self.scenes.current = None;
        self.record(frame, revision, world)
    }

    /// Make the next presentation extract the scene again, even without a tick.
    pub(crate) fn invalidate_scene(&mut self) {
        self.scenes.stale = true;
    }

    /// Whether the kept scene frame still shows the runtime.
    pub(crate) fn scene_is_current(&self, world: &World, revision: u64) -> bool {
        !self.scenes.stale
            && self
                .scenes
                .current
                .as_ref()
                .is_some_and(|sample| sample.stamp == Stamp::of(world, revision))
    }

    /// Replace the newest frame without a tick in between: the previous tick stays the one
    /// to blend from, unless the change cuts.
    pub(crate) fn replace_scene(&mut self, scene: SceneRenderFrame, revision: u64, world: &World) {
        let sample = Sample {
            stamp: Stamp::of(world, revision),
            camera: active_camera(world),
            tick: tick_of(world),
            frame: scene,
        };
        let continuous = self
            .scenes
            .current
            .as_ref()
            .is_none_or(|old| old.stamp.continues(&sample.stamp));
        if !continuous {
            self.scenes.previous = None;
            self.previous = None;
            self.reset_motion();
        }
        if let Some(old) = &self.scenes.current {
            self.scenes.camera_cut |= is_camera_cut(old, &sample);
        }
        self.scene_revision = revision;
        self.current = Some(sample.frame.sprites.clone());
        self.scenes.current = Some(sample);
        self.scenes.stale = false;
    }

    /// The scene to present `alpha` of the way from the previous tick to the current one, and
    /// whether the camera cut since the last call. `None` without a recorded scene frame.
    pub(crate) fn compose(&mut self, alpha: f64) -> Option<(SceneRenderFrame, bool)> {
        let camera_cut = std::mem::take(&mut self.scenes.camera_cut);
        let current = self.scenes.current.as_ref()?;
        let mut scene = current.frame.clone();
        scene.sprites = self.frame_at(alpha)?.into_owned();
        if let Some(previous) = &self.scenes.previous
            && alpha < 1.0
        {
            let alpha = alpha.max(0.0) as f32;
            let ticks = current.ticks_since(previous);
            if let Some(camera) = &mut scene.camera3d
                && let Some(old) = &previous.frame.camera3d
                && !is_camera_cut(previous, current)
                && let Some(world) = blend_pose(&old.world, &camera.world, alpha, ticks)
            {
                camera.world = world;
            }
            let before: HashMap<&str, &Matrix> = previous
                .frame
                .meshes
                .iter()
                .map(|draw| (draw.id.as_str(), &draw.model))
                .collect();
            for draw in &mut scene.meshes {
                if self.snaps(&draw.id) {
                    continue;
                }
                if let Some(old) = before.get(draw.id.as_str())
                    && let Some(model) = blend_pose(old, &draw.model, alpha, ticks)
                {
                    draw.model = model;
                }
            }
        }
        Some((scene, camera_cut))
    }
}

#[cfg(test)]
mod tests;
