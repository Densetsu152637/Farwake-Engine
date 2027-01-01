//! Draw encoding of the mesh path: opaque, transparent, surface-material,
//! shadow, prepass, occluder-depth and visibility-diagnostic passes.

use super::{Batch, ColorPass, MeshRenderer, MeshViewState};
use crate::context::PipelineLayouts;
use crate::error::{Context, Result};
use crate::indirect::MaterialArena;
use crate::instancing::DrawStats;
use crate::resources::GpuMesh;
use crate::shader::SurfaceOutput;
use engine_render_wgpu::GpuContext;
use std::mem::size_of_val;
use std::sync::Arc;

/// Consecutive casting instances that draw one shadow mesh with one material,
/// drawn by one instanced call in every shadow view.
pub(super) struct ShadowRun<M = Arc<GpuMesh>> {
    mesh: M,
    mesh_id: u64,
    material: u32,
    /// An opaque batch of this material, for its coverage pipeline.
    batch: usize,
    instances: std::ops::Range<u32>,
}

impl<M> ShadowRun<M> {
    /// Start a shadow run at one instance of an opaque camera batch.
    pub(super) fn caster(
        (mesh, mesh_id): (M, u64),
        material: u32,
        batch: usize,
        instance: u32,
    ) -> Self {
        Self {
            mesh,
            mesh_id,
            material,
            batch,
            instances: instance..instance + 1,
        }
    }

    /// Merge compatible neighbours only when the camera also permits batching.
    pub(super) fn push(runs: &mut Vec<Self>, caster: Self, batching: bool) {
        if batching
            && let Some(run) = runs.last_mut()
            && run.mesh_id == caster.mesh_id
            && run.material == caster.material
            && run.instances.end == caster.instances.start
        {
            run.instances.end = caster.instances.end;
        } else {
            runs.push(caster);
        }
    }
}

impl MeshRenderer {
    /// Replay the frame's compacted opaque draws without depth testing.
    pub(crate) fn draw_visibility_diagnostic(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        view: &wgpu::BindGroup,
        state: &MeshViewState,
    ) -> Result<()> {
        let output = state
            .indirect_output
            .as_ref()
            .context("the view has no compacted camera draws")?;
        pass.set_bind_group(0, view, &[]);
        for (batch, segments) in state.opaque.iter().zip(&state.indirect_ranges) {
            let pipelines = self.coverage(pass, state, batch);
            pass.set_pipeline(&pipelines.diagnostic);
            for index in segments.clone() {
                output.draw_batch(pass, index)?;
            }
        }
        Ok(())
    }

    pub(crate) fn encode_visibility(
        &self,
        gpu: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        adapter: &crate::visibility::HiZIndirect,
        masks: &engine_render_hiz::VisibilityOutput,
        state: &mut MeshViewState,
        layouts: &PipelineLayouts,
    ) -> Result<()> {
        use crate::visibility::InstanceSource;
        let stats = &mut state.upload_stats;
        let source = if let Some(scratch) = &mut state.scratch {
            let instances = state.instances.as_ref().context("missing mesh instances")?;
            InstanceSource::Resident {
                buffer: &instances.0,
                count: state.queries.len(),
                scratch,
                allocations: &mut stats.buffers,
            }
        } else {
            InstanceSource::Cpu(&state.opaque_instances)
        };
        let output = adapter.encode_source(
            gpu,
            encoder,
            masks,
            source,
            &state.visibility_batches,
            &layouts.instances,
        )?;
        if state.scratch.is_none() {
            stats.buffers += 5;
            if !state.opaque_instances.is_empty() {
                stats.writes += 1;
                stats.bytes += size_of_val(state.opaque_instances.as_slice()) as u64;
            }
        }
        state.indirect_output = Some(output);
        Ok(())
    }

    pub(crate) fn draw_occluder_depth(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        view: &wgpu::BindGroup,
        state: &MeshViewState,
    ) -> DrawStats {
        let mut stats = DrawStats::default();
        let Some((_, _, instances)) = &state.instances else {
            return stats;
        };
        pass.set_pipeline(&self.solid.occluder_depth);
        pass.set_bind_group(2, &self.solid_group, &[]);
        pass.set_bind_group(0, view, &[]);
        pass.set_bind_group(3, instances, &[]);
        for (mesh, index) in &state.occluders {
            mesh.draw(pass, *index..*index + 1);
            stats.draw_calls += 1;
            stats.instances += 1;
        }
        stats
    }

    /// Bind a batch's texture group (1) and dynamic material offsets (2).
    fn bind_batch_material(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        state: &MeshViewState,
        params: &wgpu::BindGroup,
        batch: &Batch,
    ) {
        let arena = MaterialArena::new(self.uniform_alignment, state.indirect);
        let offset = u64::from(batch.material) * arena.stride;
        pass.set_bind_group(1, &state.texture_groups[&batch.textures], &[]);
        if state.indirect {
            pass.set_bind_group(
                2,
                params,
                &[
                    offset as u32,
                    (offset + arena.indirect) as u32,
                    (offset + arena.maps) as u32,
                ],
            );
        } else {
            pass.set_bind_group(2, params, &[offset as u32, (offset + arena.maps) as u32]);
        }
    }

    /// The opaque built-in lit batches through their surface-material
    /// pipelines (shaded normal, roughness, F0 and colour). Draws the
    /// same compacted instances as [`Self::draw_opaque`] when Hi-Z indirect
    /// draws are active for SSR. Custom batches clear reconstruction coverage.
    pub fn draw_surface_material(
        &self,
        output: SurfaceOutput,
        pass: &mut wgpu::RenderPass<'_>,
        view: &wgpu::BindGroup,
        state: &MeshViewState,
    ) -> Result<DrawStats> {
        let mut stats = DrawStats::default();
        let (Some((_, _, instances)), Some((_, _, params))) = (&state.instances, &state.params)
        else {
            return Ok(stats);
        };
        pass.set_bind_group(0, view, &[]);
        pass.set_bind_group(3, instances, &[]);
        let mut current = None;
        let clear = self.clear_guides[usize::from(state.indirect)].as_ref();
        for (index, batch) in state.opaque.iter().enumerate() {
            let pipeline = match (batch.lit, output) {
                (false, SurfaceOutput::Specular) => continue,
                (false, SurfaceOutput::Diffuse) => clear.context("empty guide pipeline missing")?,
                (true, _) => self
                    .surface_pipeline(batch.program, output)
                    .context("lit surface pipeline missing")?,
            };
            let key = (batch.program, batch.lit);
            if current != Some(key) {
                pass.set_pipeline(pipeline);
                current = Some(key);
            }
            self.bind_batch_material(pass, state, params, batch);
            if batch.second_stream {
                batch.mesh.bind_uv2(pass);
            }
            // Reconstruction precedes Hi-Z compaction, like the normal prepass.
            match state
                .indirect_output
                .as_ref()
                .filter(|_| output == SurfaceOutput::Specular)
            {
                Some(output) => {
                    for segment in state.indirect_ranges[index].clone() {
                        output.draw_batch(pass, segment)?;
                        stats.draw_calls += 1;
                    }
                    stats.instances += batch.instances.len();
                }
                None => {
                    batch.mesh.draw(pass, batch.instances.clone());
                    stats.draw_calls += 1;
                    stats.instances += batch.instances.len();
                }
            }
        }
        Ok(stats)
    }

    fn draw_batches(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        view: &wgpu::BindGroup,
        state: &MeshViewState,
        batches: &[Batch],
        kind: ColorPass,
    ) -> DrawStats {
        let mut stats = DrawStats::default();
        let (Some((_, _, instances)), Some((_, _, params))) = (&state.instances, &state.params)
        else {
            return stats;
        };
        pass.set_bind_group(0, view, &[]);
        pass.set_bind_group(3, instances, &[]);
        let mut current = None;
        for batch in batches {
            let Some(pipeline) = self.pipeline(batch.program, kind) else {
                continue;
            };
            if current != Some(batch.program) {
                pass.set_pipeline(pipeline);
                current = Some(batch.program);
            }
            self.bind_batch_material(pass, state, params, batch);
            if batch.second_stream {
                batch.mesh.bind_uv2(pass);
            }
            batch.mesh.draw(pass, batch.instances.clone());
            stats.draw_calls += 1;
            stats.instances += batch.instances.len();
        }
        stats
    }

    pub fn draw_opaque(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        view: &wgpu::BindGroup,
        state: &MeshViewState,
    ) -> Result<DrawStats> {
        let Some(output) = &state.indirect_output else {
            return Ok(self.draw_batches(pass, view, state, &state.opaque, ColorPass::Opaque));
        };
        let Some((_, _, params)) = &state.params else {
            return Ok(DrawStats::default());
        };
        let mut stats = DrawStats::default();
        pass.set_bind_group(0, view, &[]);
        let mut current = None;
        for (batch, segments) in state.opaque.iter().zip(&state.indirect_ranges) {
            let Some(pipeline) = self.pipeline(batch.program, ColorPass::Opaque) else {
                continue;
            };
            if current != Some(batch.program) {
                pass.set_pipeline(pipeline);
                current = Some(batch.program);
            }
            self.bind_batch_material(pass, state, params, batch);
            for index in segments.clone() {
                output.draw_batch(pass, index)?;
                stats.draw_calls += 1;
            }
            // The GPU survivor count is not read back synchronously. This is
            // the candidate count, not a claim about drawn instances.
            stats.instances += batch.instances.len();
        }
        Ok(stats)
    }

    pub fn draw_transparent(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        view: &wgpu::BindGroup,
        state: &MeshViewState,
    ) -> DrawStats {
        self.draw_batches(
            pass,
            view,
            state,
            &state.transparent,
            ColorPass::Transparent,
        )
    }

    pub(crate) fn draw_submerged(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        view: &wgpu::BindGroup,
        state: &MeshViewState,
    ) -> DrawStats {
        self.draw_batches(pass, view, state, &state.transparent, ColorPass::Submerged)
    }

    /// Depth-only casters into one atlas tile.
    pub fn draw_shadow(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        view: &wgpu::BindGroup,
        state: &MeshViewState,
        offset: u32,
        visible: Option<impl Fn(u32) -> bool>,
    ) -> DrawStats {
        let mut stats = DrawStats::default();
        let Some((_, _, instances)) = &state.instances else {
            return stats;
        };
        pass.set_bind_group(0, view, &[]);
        pass.set_bind_group(1, &self.shadow_index.1, &[offset]);
        pass.set_bind_group(3, instances, &[]);
        let mut cast = |batch: &Batch, mesh: &GpuMesh, instances: std::ops::Range<u32>| {
            let pipelines = self.coverage(pass, state, batch);
            pass.set_pipeline(&pipelines.shadow);
            let mut draw = |range: std::ops::Range<u32>| {
                stats.draw_calls += 1;
                stats.instances += range.len();
                mesh.draw(pass, range);
            };
            match &visible {
                Some(keep) => visible_runs(instances, keep, draw),
                None => draw(instances),
            }
        };
        if let Some(runs) = &state.shadow_base {
            for run in runs {
                cast(&state.opaque[run.batch], &run.mesh, run.instances.clone());
            }
        } else {
            for batch in state.opaque.iter().filter(|b| b.casts) {
                cast(batch, &batch.mesh, batch.instances.clone());
            }
        }
        stats
    }

    /// Opaque meshes with an engine prepass pipeline (motion or normals).
    pub fn draw_prepass(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        view: &wgpu::BindGroup,
        state: &MeshViewState,
        normals: bool,
    ) -> DrawStats {
        let mut stats = DrawStats::default();
        let Some((_, _, instances)) = &state.instances else {
            return stats;
        };
        pass.set_bind_group(0, view, &[]);
        pass.set_bind_group(3, instances, &[]);
        for batch in &state.opaque {
            let pipelines = self.coverage(pass, state, batch);
            pass.set_pipeline(if normals {
                &pipelines.normals
            } else {
                &pipelines.motion
            });
            stats.instances += batch.instances.len();
            if !normals && let Some((_, current)) = &batch.mesh.motion {
                // Shared current geometry may have distinct prior poses per instance.
                for index in batch.instances.clone() {
                    if let Some(previous) = state.prior_vertices.get(&index) {
                        pass.set_pipeline(&pipelines.deformed);
                        pass.set_vertex_buffer(1, previous.slice(..));
                    } else {
                        pass.set_pipeline(&pipelines.reset_motion);
                    }
                    batch.mesh.draw_vertices(pass, index..index + 1, current);
                    stats.draw_calls += 1;
                }
            } else {
                batch.mesh.draw(pass, batch.instances.clone());
                stats.draw_calls += 1;
            }
        }
        stats
    }
}

// Keep instance offsets stable without compacting or uploading another buffer.
fn visible_runs(
    range: std::ops::Range<u32>,
    keep: impl Fn(u32) -> bool,
    mut draw: impl FnMut(std::ops::Range<u32>),
) {
    let mut start = range.start;
    let end = range.end;
    for index in range {
        if !keep(index) {
            if start < index {
                draw(start..index);
            }
            start = index + 1;
        }
    }
    if start < end {
        draw(start..end);
    }
}

#[test]
fn shadow_runs_keep_original_instance_indices_and_holes() {
    let mut runs = Vec::new();
    visible_runs(4..12, |i| !matches!(i, 4 | 7 | 8 | 10), |r| runs.push(r));
    assert_eq!(runs, [5..7, 9..10, 11..12]);
    visible_runs(0..8, |_| false, |_| panic!("no survivors"));
}

#[test]
fn shadow_casters_join_runs_by_mesh_and_material() {
    let mut runs = Vec::new();
    // (mesh, material, batch, instance): a second batch continues the first
    // run; another mesh, another material or a gap starts a run.
    for (mesh, material, batch, instance) in [
        (1, 0, 0, 0),
        (1, 0, 0, 1),
        (1, 0, 1, 2),
        (2, 0, 1, 3),
        (2, 1, 2, 4),
        (2, 1, 2, 6),
    ] {
        let caster = ShadowRun::caster(((), mesh), material, batch, instance);
        ShadowRun::push(&mut runs, caster, true);
    }
    let runs: Vec<_> = runs.into_iter().map(|r| (r.instances, r.batch)).collect();
    assert_eq!(runs, [(0..3, 0), (3..4, 1), (4..5, 2), (6..7, 2)]);
}

#[test]
fn reference_shadow_casters_keep_one_draw_per_instance() {
    let mut runs = Vec::new();
    for instance in 0..100 {
        let caster = ShadowRun::caster(((), 1), 0, instance as usize, instance);
        ShadowRun::push(&mut runs, caster, false);
    }
    assert_eq!(runs.len(), 100);
    for (index, run) in runs.iter().enumerate() {
        let instance = index as u32;
        assert_eq!(run.batch, index);
        assert_eq!(run.instances, instance..instance + 1);
    }
}
