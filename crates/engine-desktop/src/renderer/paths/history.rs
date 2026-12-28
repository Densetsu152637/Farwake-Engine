//! One history for the main camera. Retaining mesh and texture Arcs makes
//! identity comparisons safe even when a scene replaces assets between frames.
use super::{inputs, resolve::Resolve};
use crate::error::Result;
use engine_project::{
    lights::LightInstance3D,
    rendering3d::{CameraInstance3D, MeshDraw3D, SceneRenderFrame},
};
use engine_render_rt::{
    InstanceId, PathTracerParams, RtDevice, RtIndices, RtInstanceDesc, RtMeshData, RtScene,
    RtSceneLimits, transport::ScenePathTracer,
};
use std::{collections::HashMap, sync::Arc};

pub(in crate::renderer) struct History {
    scene: RtScene,
    ids: Vec<InstanceId>,
    draws: Vec<MeshDraw3D>,
    lights: Vec<LightInstance3D>,
    camera: CameraInstance3D,
    origin: [f64; 3],
    pub(super) tracer: ScenePathTracer,
    pub(super) resolve: Resolve,
}

fn transform(m: [[f32; 4]; 4]) -> [f32; 12] {
    std::array::from_fn(|i| m[i % 4][i / 4])
}

fn geometry(rt: &RtDevice, frame: &SceneRenderFrame) -> Result<(RtScene, Vec<InstanceId>)> {
    let mut scene = RtScene::new(rt, RtSceneLimits::for_device(rt.limits()))?;
    let mut meshes = HashMap::new();
    let mut ids = Vec::with_capacity(frame.meshes.len());
    for (index, d) in frame.meshes.iter().enumerate() {
        let key = Arc::as_ptr(&d.mesh);
        let mesh = if let Some(id) = meshes.get(&key) {
            *id
        } else {
            let positions = d
                .mesh
                .vertices
                .iter()
                .map(|v| v.position)
                .collect::<Vec<_>>();
            let id = scene.add_mesh(&RtMeshData {
                positions: &positions,
                indices: RtIndices::U32(&d.mesh.indices),
                normals: (!d.mesh.normals.is_empty()).then_some(&d.mesh.normals),
            })?;
            meshes.insert(key, id);
            id
        };
        ids.push(scene.add_instance(&RtInstanceDesc {
            mesh,
            transform: transform(d.model),
            mask: 0xff,
            custom_index: 0,
            material_index: index as u32,
        })?);
    }
    scene.commit()?;
    Ok((scene, ids))
}

fn same_geometry(old: &[MeshDraw3D], new: &[MeshDraw3D]) -> bool {
    old.len() == new.len()
        && old
            .iter()
            .zip(new)
            .all(|(a, b)| a.id == b.id && Arc::ptr_eq(&a.mesh, &b.mesh))
}

fn same_surface(a: &MeshDraw3D, b: &MeshDraw3D) -> bool {
    a.material == b.material
        && match (&a.texture, &b.texture) {
            (Some(x), Some(y)) => Arc::ptr_eq(x, y),
            (None, None) => true,
            _ => false,
        }
}

impl History {
    pub(super) fn new(
        rt: &RtDevice,
        frame: &SceneRenderFrame,
        camera: &CameraInstance3D,
        size: [u32; 2],
        output: [u32; 2],
    ) -> Result<Self> {
        let (scene, ids) = geometry(rt, frame)?;
        let tracer = inputs::with_tables(frame, |m, l| {
            Ok(ScenePathTracer::new(rt, size[0], size[1], m, l)?)
        })?;
        Ok(Self {
            scene,
            ids,
            draws: frame.meshes.clone(),
            lights: frame.lights.clone(),
            camera: camera.clone(),
            origin: frame.applied_origin,
            tracer,
            resolve: Resolve::new(rt.device(), output)?,
        })
    }

    /// Whether the uploaded geometry and shading tables still describe `frame`.
    pub(super) fn is_current(&self, frame: &SceneRenderFrame, camera: &CameraInstance3D) -> bool {
        same_geometry(&self.draws, &frame.meshes)
            && self
                .draws
                .iter()
                .zip(&frame.meshes)
                .all(|(a, b)| same_surface(a, b))
            && self.lights == frame.lights
            && self.camera.camera.lighting == camera.camera.lighting
    }

    pub(super) fn sync(
        &mut self,
        rt: &RtDevice,
        frame: &SceneRenderFrame,
        camera: &CameraInstance3D,
    ) -> Result<()> {
        let rebuilt = !same_geometry(&self.draws, &frame.meshes);
        if rebuilt {
            (self.scene, self.ids) = geometry(rt, frame)?;
        } else {
            for ((a, b), &id) in self.draws.iter().zip(&frame.meshes).zip(&self.ids) {
                if a.model != b.model {
                    self.scene.set_instance_transform(id, transform(b.model))?;
                }
            }
            if self.scene.is_dirty() {
                self.scene.commit()?;
                self.tracer.reset();
            }
        }
        let lighting =
            self.lights != frame.lights || self.camera.camera.lighting != camera.camera.lighting;
        if rebuilt
            || lighting
            || !self
                .draws
                .iter()
                .zip(&frame.meshes)
                .all(|(a, b)| same_surface(a, b))
        {
            inputs::with_tables(frame, |m, l| Ok(self.tracer.set_shading(m, l)?))?;
            self.draws.clone_from(&frame.meshes);
            self.lights.clone_from(&frame.lights);
        } else {
            for (a, b) in self.draws.iter_mut().zip(&frame.meshes) {
                a.model = b.model;
            }
        }
        if self.camera.world != camera.world
            || self.camera.camera != camera.camera
            || self.origin != frame.applied_origin
        {
            self.tracer.reset();
            self.camera = camera.clone();
            self.origin = frame.applied_origin;
        }
        Ok(())
    }

    pub(super) fn sample(&mut self, rt: &RtDevice, p: &PathTracerParams) -> Result<()> {
        let mut encoder = rt.device().create_command_encoder(&Default::default());
        self.tracer.record_frame(&mut encoder, &self.scene, p)?;
        self.resolve
            .encode(rt.device(), &mut encoder, self.tracer.output_view());
        rt.queue().submit([encoder.finish()]);
        Ok(())
    }
}
