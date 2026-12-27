//! Linear conversion before the ordinary post and presentation stages.
use crate::error::{Error, Result};

const SOURCE: &str = include_str!("resolve.wgsl");

pub(super) struct Resolve {
    pipeline: wgpu::ComputePipeline,
    pub(super) output: wgpu::TextureView,
    pub(super) size: [u32; 2],
}

impl Resolve {
    /// Fails when wgpu or the shader compiler rejects the pipeline.
    pub(super) fn new(device: &wgpu::Device, size: [u32; 2]) -> Result<Self> {
        let label = Some("camera paths linear resolve");
        let (pipeline, captured) = engine_render_wgpu::capture_errors(device, || {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label,
                source: wgpu::ShaderSource::Wgsl(SOURCE.into()),
            });
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label,
                layout: None,
                module: &module,
                entry_point: Some("resolve"),
                compilation_options: Default::default(),
                cache: None,
            })
        });
        if let Some(error) = captured {
            return Err(Error::Invalid(format!("camera paths resolve: {error}")));
        }
        let output = device
            .create_texture(&wgpu::TextureDescriptor {
                label,
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        Ok(Self {
            pipeline,
            output,
            size,
        })
    }

    pub(super) fn encode(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input: &wgpu::TextureView,
    ) {
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("camera path textures"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(input),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&self.output),
                },
            ],
        });
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(self.size[0].div_ceil(8), self.size[1].div_ceil(8), 1);
    }
}

#[test]
fn paths_shader_validates() {
    let module = naga::front::wgsl::parse_str(SOURCE).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap();
}
