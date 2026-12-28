//! The `ocean-path` film: a baked noise lattice and two light volumes, built by
//! compute passes on the engine's device and marched by the title pass.
use engine_render_wgpu::{GpuContext, OffscreenTarget};
use std::collections::VecDeque;

const LATTICE: u32 = 1024;
const VOLUME: [u32; 3] = [256, 96, 64];
const WORKGROUP: u32 = 4;
const FRAMES_IN_FLIGHT: usize = 2;

type Error = Box<dyn std::error::Error>;

pub struct Film {
    gpu: GpuContext,
    target: OffscreenTarget,
    camera: wgpu::Buffer,
    triangle: wgpu::Buffer,
    /// Direct then indirect light, each with its two bind groups.
    volumes: [(wgpu::ComputePipeline, [wgpu::BindGroup; 2]); 2],
    draw: (wgpu::RenderPipeline, [wgpu::BindGroup; 2]),
    pending: VecDeque<wgpu::SubmissionIndex>,
}

fn supported(gpu: &GpuContext) -> Result<(), Error> {
    use wgpu::TextureUsages as Usage;
    let adapter = &gpu.adapter;
    let limits = gpu.device.limits();
    let has = |format, usage| {
        let features = adapter.get_texture_format_features(format);
        features.allowed_usages.contains(usage)
    };
    let missing = if !adapter
        .get_downlevel_capabilities()
        .flags
        .contains(wgpu::DownlevelFlags::COMPUTE_SHADERS)
    {
        "compute shaders"
    } else if !has(
        wgpu::TextureFormat::Rgba16Float,
        Usage::STORAGE_BINDING | Usage::TEXTURE_BINDING,
    ) {
        "rgba16float storage textures"
    } else if !has(
        wgpu::TextureFormat::R16Float,
        Usage::RENDER_ATTACHMENT | Usage::TEXTURE_BINDING,
    ) {
        "renderable r16float textures"
    } else if limits.max_storage_textures_per_shader_stage < 1
        || limits.max_compute_invocations_per_workgroup < WORKGROUP.pow(3)
        || limits.max_compute_workgroups_per_dimension < VOLUME[0] / WORKGROUP
        || limits.max_texture_dimension_3d < VOLUME[0]
        || limits.max_texture_dimension_2d < LATTICE
    {
        "the compute and texture limits of its light volumes"
    } else {
        return Ok(());
    };
    Err(format!(
        "ocean-path needs {missing}, which {} does not offer; use the ocean scene",
        adapter.get_info().name
    )
    .into())
}

fn texture(
    gpu: &GpuContext,
    size: [u32; 3],
    dimension: wgpu::TextureDimension,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::TextureView {
    gpu.device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("Farwake volume input"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: size[2],
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension,
            format,
            usage,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

fn sampler(gpu: &GpuContext, address: wgpu::AddressMode) -> wgpu::Sampler {
    gpu.device.create_sampler(&wgpu::SamplerDescriptor {
        address_mode_u: address,
        address_mode_v: address,
        address_mode_w: address,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    })
}

fn group(
    gpu: &GpuContext,
    layout: &wgpu::BindGroupLayout,
    entries: &[(u32, wgpu::BindingResource)],
) -> wgpu::BindGroup {
    let entries: Vec<_> = entries
        .iter()
        .map(|(binding, resource)| wgpu::BindGroupEntry {
            binding: *binding,
            resource: resource.clone(),
        })
        .collect();
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &entries,
    })
}

fn module(gpu: &GpuContext, source: String) -> wgpu::ShaderModule {
    gpu.device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Farwake volume"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        })
}

fn pipeline(
    gpu: &GpuContext,
    module: &wgpu::ShaderModule,
    fragment: &str,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    gpu.device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(fragment),
            layout: None,
            vertex: wgpu::VertexState {
                module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 8,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2],
                })],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some(fragment),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        })
}

fn draw(
    encoder: &mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    triangle: &wgpu::Buffer,
    groups: &[wgpu::BindGroup],
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: Default::default(),
        })],
        ..Default::default()
    });
    pass.set_pipeline(pipeline);
    pass.set_vertex_buffer(0, triangle.slice(..));
    for (index, group) in (0..).zip(groups) {
        pass.set_bind_group(index, group, &[]);
    }
    pass.draw(0..3, 0..1);
}

impl Film {
    /// `source` is the assembled film shader and `bake` the lattice shader.
    /// Both must see the same `LATTICE`, which is prepended here.
    pub fn new(
        gpu: &GpuContext,
        width: u32,
        height: u32,
        source: &str,
        bake: &str,
    ) -> Result<Self, Error> {
        supported(gpu)?;
        let target = OffscreenTarget::new(gpu, width, height)?;
        let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let film = Self::build(gpu, target, source, bake);
        if let Some(error) = pollster::block_on(scope.pop()) {
            return Err(format!("ocean-path setup failed: {error}").into());
        }
        gpu.check_errors()?;
        Ok(film)
    }

    fn build(gpu: &GpuContext, target: OffscreenTarget, source: &str, bake: &str) -> Self {
        use wgpu::{BindingResource as Bind, TextureDimension as Dim, TextureUsages as Usage};
        let buffer = |size, usage| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let camera = buffer(64, wgpu::BufferUsages::UNIFORM);
        let triangle = buffer(24, wgpu::BufferUsages::VERTEX);
        let corners = [-1f32, -1., 3., -1., -1., 3.];
        gpu.queue
            .write_buffer(&triangle, 0, bytemuck::cast_slice(&corners));
        let header = format!("const LATTICE = {LATTICE}.;\n");

        let lattice = texture(
            gpu,
            [LATTICE, LATTICE, 1],
            Dim::D2,
            wgpu::TextureFormat::R16Float,
            Usage::RENDER_ATTACHMENT | Usage::TEXTURE_BINDING,
        );
        let baker = pipeline(
            gpu,
            &module(gpu, format!("{header}{bake}")),
            "fs_bake",
            wgpu::TextureFormat::R16Float,
        );
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        draw(&mut encoder, &lattice, &baker, &triangle, &[]);
        gpu.queue.submit([encoder.finish()]);

        let volume = || {
            texture(
                gpu,
                VOLUME,
                Dim::D3,
                wgpu::TextureFormat::Rgba16Float,
                Usage::STORAGE_BINDING | Usage::TEXTURE_BINDING,
            )
        };
        let (direct, indirect) = (volume(), volume());
        let wrap = sampler(gpu, wgpu::AddressMode::Repeat);
        let edge = sampler(gpu, wgpu::AddressMode::ClampToEdge);
        let shader = module(gpu, format!("{header}{source}"));
        let compute = |entry| {
            gpu.device
                .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(entry),
                    layout: None,
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    cache: None,
                })
        };
        // Every pipeline has its own derived layout, holding what it reads.
        let noise = |layout: &wgpu::BindGroupLayout| {
            group(
                gpu,
                layout,
                &[
                    (0, camera.as_entire_binding()),
                    (1, Bind::TextureView(&lattice)),
                    (2, Bind::Sampler(&wrap)),
                ],
            )
        };
        let first = compute("direct_volume");
        let first_groups = [
            noise(&first.get_bind_group_layout(0)),
            group(
                gpu,
                &first.get_bind_group_layout(1),
                &[(3, Bind::TextureView(&direct))],
            ),
        ];
        let second = compute("indirect_volume");
        let second_groups = [
            group(gpu, &second.get_bind_group_layout(0), &[]),
            group(
                gpu,
                &second.get_bind_group_layout(1),
                &[
                    (0, Bind::TextureView(&direct)),
                    (2, Bind::Sampler(&edge)),
                    (4, Bind::TextureView(&indirect)),
                ],
            ),
        ];
        let title = pipeline(gpu, &shader, "fs_main", target.info.format);
        let title_groups = [
            noise(&title.get_bind_group_layout(0)),
            group(
                gpu,
                &title.get_bind_group_layout(1),
                &[
                    (0, Bind::TextureView(&direct)),
                    (1, Bind::TextureView(&indirect)),
                    (2, Bind::Sampler(&edge)),
                ],
            ),
        ];
        Self {
            gpu: gpu.clone(),
            target,
            camera,
            triangle,
            volumes: [(first, first_groups), (second, second_groups)],
            draw: (title, title_groups),
            pending: VecDeque::new(),
        }
    }

    /// Submit one frame. `lit` rebuilds the volumes, which the frames after the
    /// backdrop has faded to black do not read.
    pub fn render(&mut self, camera: &[f32; 16], lit: bool) -> Result<(), Error> {
        if self.pending.len() == FRAMES_IN_FLIGHT {
            self.gpu.device.poll(wgpu::PollType::Wait {
                submission_index: self.pending.pop_front(),
                timeout: None,
            })?;
        }
        self.gpu
            .queue
            .write_buffer(&self.camera, 0, bytemuck::cast_slice(camera));
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        if lit {
            // One pass each: the second reads what the first wrote.
            for (pipeline, groups) in &self.volumes {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(pipeline);
                for (index, group) in (0..).zip(groups) {
                    pass.set_bind_group(index, group, &[]);
                }
                let [x, y, z] = VOLUME.map(|cells| cells / WORKGROUP);
                pass.dispatch_workgroups(x, y, z);
            }
        }
        let (pipeline, groups) = &self.draw;
        draw(
            &mut encoder,
            &self.target.view,
            pipeline,
            &self.triangle,
            groups,
        );
        self.pending
            .push_back(self.gpu.queue.submit([encoder.finish()]));
        Ok(())
    }

    /// Wait for the submitted frames and return the last one as RGBA8.
    pub fn read(&mut self) -> Result<Vec<u8>, Error> {
        let pixels = self.target.read_rgba(&self.gpu)?;
        self.pending.clear();
        Ok(pixels)
    }
}
