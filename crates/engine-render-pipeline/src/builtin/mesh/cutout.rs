//! Masked auxiliary passes use the same material bytes and base image as color.
//! Group 1 stays available for the shadow view index on both material layouts.
use super::{
    Batch, MATERIAL_BYTES, MeshRenderer, MeshViewState, PassPipelines, pipelines,
    upload::UploadInputs,
};
use crate::error::{Context, Result};
use crate::indirect::MaterialArena;

pub(super) fn layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let binding = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        ty,
        visibility: wgpu::ShaderStages::FRAGMENT,
        count: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("mesh cutout coverage"),
        entries: &[
            binding(
                0,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(MATERIAL_BYTES),
                },
            ),
            binding(
                1,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            binding(
                2,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
        ],
    })
}

pub(super) fn solid_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    white: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("unused solid coverage"),
        size: MATERIAL_BYTES,
        usage: wgpu::BufferUsages::UNIFORM,
        mapped_at_creation: false,
    });
    group(device, layout, &buffer, 0, white, sampler)
}

fn group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    buffer: &wgpu::Buffer,
    offset: u64,
    base: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
    let uniform = wgpu::BufferBinding {
        buffer,
        offset,
        size: wgpu::BufferSize::new(MATERIAL_BYTES),
    };
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("mesh cutout coverage"),
        layout,
        entries: &[
            entry(0, wgpu::BindingResource::Buffer(uniform)),
            entry(1, wgpu::BindingResource::TextureView(base)),
            entry(2, wgpu::BindingResource::Sampler(sampler)),
        ],
    })
}

impl MeshRenderer {
    pub(super) fn prepare_masks(
        &mut self,
        uploads: &UploadInputs<'_, '_>,
        state: &mut MeshViewState,
        arena: &MaterialArena,
    ) -> Result<()> {
        state.masks.clear();
        let device = &uploads.gpu.device;
        for batch in &state.opaque {
            let mesh = &uploads.meshes[batch.source];
            if mesh.params.alpha_cutoff.is_none() || state.masks.contains_key(&batch.material) {
                continue;
            }
            if self.cutout.is_none() {
                self.cutout = Some(pipelines::pass_pipelines(
                    device,
                    uploads.layouts,
                    &self.shadow_layout,
                    &self.mask_layout,
                    Some(&self.solid.occluder_depth),
                )?);
            }
            let (buffer, _, _) = state.params.as_ref().context("missing mesh uniforms")?;
            let base = mesh.base_color.as_ref().unwrap_or(&self.white);
            let group = group(
                device,
                &self.mask_layout,
                buffer,
                u64::from(batch.material) * arena.stride,
                &base.view,
                &self.sampler,
            );
            state.masks.insert(batch.material, group);
        }
        Ok(())
    }

    pub(super) fn coverage(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        state: &MeshViewState,
        batch: &Batch,
    ) -> &PassPipelines {
        if let Some(masked) = &self.cutout
            && let Some(group) = state.masks.get(&batch.material)
        {
            pass.set_bind_group(2, group, &[]);
            masked
        } else {
            pass.set_bind_group(2, &self.solid_group, &[]);
            &self.solid
        }
    }
}
