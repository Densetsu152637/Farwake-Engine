//! Programs and pipelines of the mesh path: material programs, the shadow,
//! motion, normals, occluder-depth and diagnostic pipelines.

mod refraction;

use super::{ColorPass, MeshRenderer, PassPipelines, Program, ProgramVariant};
use crate::context::PipelineLayouts;
use crate::error::{Context, Result, ensure};
use crate::pipeline::create_concurrently;
use crate::resources::{ENGINE_UV2_LAYOUT, ENGINE_VERTEX_LAYOUT, GpuTexture};
use crate::scoped;
use crate::shader::{
    LIT_WGSL, MOTION_WGSL, NORMALS_WGSL, SHADOW_WGSL, ShaderComposer, SurfaceOutput,
    lit_lightmap_source, lit_surface_source, mesh_program,
};
use crate::source_cache::SourceCache;
use crate::targets::{
    DEPTH_FORMAT, HDR_FORMAT, MOTION_FORMAT, NORMALS_FORMAT, SURFACE_MATERIAL_FORMAT,
};
use engine_render_wgpu::GpuContext;
use std::collections::HashMap;

fn module(device: &wgpu::Device, label: &str, source: &str) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    })
}

fn depth_state(write: bool) -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: Some(write),
        depth_compare: Some(wgpu::CompareFunction::LessEqual),
        stencil: Default::default(),
        bias: Default::default(),
    }
}

const PREVIOUS_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: ENGINE_VERTEX_LAYOUT.array_stride,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![4 => Float32x3],
};

/// Inputs of [`mesh_pipeline`]: one engine-vertex mesh pipeline.
struct MeshPipeline<'a> {
    label: &'a str,
    layout: &'a wgpu::PipelineLayout,
    module: &'a wgpu::ShaderModule,
    /// Colour target and blend; `None` builds a depth-only pipeline.
    target: Option<(wgpu::TextureFormat, Option<wgpu::BlendState>)>,
    depth_write: bool,
    masked: bool,
    /// Bind the second (lightmap) UV vertex buffer.
    uv2: bool,
    entry: &'static str,
}

fn mesh_pipeline(device: &wgpu::Device, desc: MeshPipeline<'_>) -> wgpu::RenderPipeline {
    let MeshPipeline {
        label,
        layout,
        module,
        target,
        depth_write,
        masked,
        uv2,
        entry,
    } = desc;
    let targets = target.map(|(format, blend)| wgpu::ColorTargetState {
        format,
        blend,
        write_mask: wgpu::ColorWrites::ALL,
    });
    let targets = [targets];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            buffers: if entry == "vs_deformed" {
                &[Some(ENGINE_VERTEX_LAYOUT), Some(PREVIOUS_LAYOUT)]
            } else if uv2 {
                &[Some(ENGINE_VERTEX_LAYOUT), Some(ENGINE_UV2_LAYOUT)]
            } else {
                &[Some(ENGINE_VERTEX_LAYOUT)]
            },
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(depth_state(depth_write)),
        multisample: Default::default(),
        fragment: (target.is_some() || masked).then(|| wgpu::FragmentState {
            module,
            entry_point: Some(if masked { "fs_masked" } else { "fs_main" }),
            compilation_options: Default::default(),
            targets: if target.is_some() { &targets } else { &[] },
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// The surface-material variant of a built-in lit program: three colour
/// outputs, depth-tested against (not writing) the final scene depth.
fn surface_material_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    uv2: bool,
) -> wgpu::RenderPipeline {
    let target = Some(wgpu::ColorTargetState {
        format: SURFACE_MATERIAL_FORMAT,
        blend: None,
        write_mask: wgpu::ColorWrites::ALL,
    });
    let targets = [target.clone(), target.clone(), target];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("engine surface material"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: if uv2 {
                &[Some(ENGINE_VERTEX_LAYOUT), Some(ENGINE_UV2_LAYOUT)]
            } else {
                &[Some(ENGINE_VERTEX_LAYOUT)]
            },
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(depth_state(false)),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &targets,
        }),
        multiview_mask: None,
        cache: None,
    })
}

const CLEAR_GUIDES: &str = concat!(
    include_str!("../../wgsl/hiz_depth.wgsl"),
    "
struct EmptyGuides {
    @location(0) normal_roughness: vec4<f32>,
    @location(1) specular: vec4<f32>,
    @location(2) diffuse: vec4<f32>,
}
@fragment fn fs_main() -> EmptyGuides { return EmptyGuides(); }"
);

/// Custom shaders have no material contract. Rasterize the same geometry
/// as the depth prepass so a later coplanar draw erases previous guides.
fn clear_guide_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
) -> Result<wgpu::RenderPipeline> {
    let source = ShaderComposer::new().compose(CLEAR_GUIDES)?;
    scoped(device, || {
        let module = module(device, "engine empty guides", &source);
        Ok(surface_material_pipeline(device, layout, &module, false))
    })
}

/// Compile the surface-material variant of the built-in lit program.
fn surface_program_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    indirect: bool,
    lightmapped: bool,
    output: SurfaceOutput,
) -> Result<wgpu::RenderPipeline> {
    let lit = if lightmapped {
        lit_lightmap_source()?
    } else {
        LIT_WGSL.to_owned()
    };
    let composed = mesh_program(device, &lit_surface_source(&lit, output)?, indirect)?;
    scoped(device, || {
        let module = module(device, "engine surface material", &composed);
        Ok(surface_material_pipeline(
            device,
            layout,
            &module,
            lightmapped,
        ))
    })
    .context("creating the surface-material pipeline")
}

/// Depth-free flat-colour pipeline replaying compacted camera draws.
fn diagnostic_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    masked: bool,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("engine hiz diagnostic"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(ENGINE_VERTEX_LAYOUT)],
        },
        primitive: Default::default(),
        // Omitted pixels can only be caused by culling, never by depth.
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(if masked { "fs_masked" } else { "fs_main" }),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba8Unorm,
                // Colour keeps the last tag; alpha counts covering fragments.
                blend: Some(wgpu::BlendState {
                    color: wgpu::BlendComponent::REPLACE,
                    alpha: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::One,
                        dst_factor: wgpu::BlendFactor::One,
                        operation: wgpu::BlendOperation::Add,
                    },
                }),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Material pipeline layouts: legacy and (when available) native indirect.
fn material_layouts(
    device: &wgpu::Device,
    layouts: &PipelineLayouts,
) -> (wgpu::PipelineLayout, Option<wgpu::PipelineLayout>) {
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("engine material layout"),
        bind_group_layouts: &[
            Some(&layouts.view),
            Some(&layouts.material_textures),
            Some(&layouts.material_params),
            Some(&layouts.instances),
        ],
        immediate_size: 0,
    });
    let indirect_pipeline_layout = layouts.indirect_material.as_ref().map(|indirect| {
        device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("engine indirect material layout"),
            bind_group_layouts: &[
                Some(&layouts.view),
                Some(&indirect.textures),
                Some(&indirect.params),
                Some(&layouts.instances),
            ],
            immediate_size: 0,
        })
    });
    (pipeline_layout, indirect_pipeline_layout)
}

/// The shadow-index layout and its uniform buffer of per-shadow indices at
/// dynamic offsets.
fn shadow_indices(gpu: &GpuContext) -> (wgpu::BindGroupLayout, (wgpu::Buffer, wgpu::BindGroup)) {
    let device = &gpu.device;
    let shadow_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("engine shadow pass"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: wgpu::BufferSize::new(16),
            },
            count: None,
        }],
    });
    let alignment = u64::from(device.limits().min_uniform_buffer_offset_alignment).max(16);
    let index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("engine shadow indices"),
        size: alignment * crate::lights::MAX_SHADOWS as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut indices = vec![0u8; (alignment * crate::lights::MAX_SHADOWS as u64) as usize];
    for i in 0..crate::lights::MAX_SHADOWS {
        let at = i * alignment as usize;
        indices[at..at + 4].copy_from_slice(&(i as u32).to_ne_bytes());
    }
    gpu.queue.write_buffer(&index_buffer, 0, &indices);
    let index_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("engine shadow indices"),
        layout: &shadow_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &index_buffer,
                offset: 0,
                size: wgpu::BufferSize::new(16),
            }),
        }],
    });
    (shadow_layout, (index_buffer, index_group))
}

/// The composed WGSL of one program.
fn program_source(
    device: &wgpu::Device,
    source: Option<&str>,
    indirect: bool,
    lightmapped: bool,
    geometry: bool,
) -> Result<String> {
    if geometry {
        mesh_program(device, &crate::shader::lit_geometry_source()?, indirect)
    } else if lightmapped {
        ensure!(
            indirect && source.is_none(),
            "lightmaps need the native indirect path and the built-in lit shader"
        );
        mesh_program(device, &lit_lightmap_source()?, true)
    } else {
        mesh_program(device, source.unwrap_or(LIT_WGSL), indirect)
    }
}

/// The opaque and transparent pipelines of a composed material program, created at the
/// same time.
fn material_pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    composed: &str,
    uv2: bool,
) -> Result<(wgpu::RenderPipeline, wgpu::RenderPipeline)> {
    let compile = || -> Result<_> {
        let module = scoped(device, || Ok(module(device, "engine material", composed)))?;
        let [opaque, transparent] = create_concurrently(
            device,
            [
                ("engine opaque material", None, true),
                (
                    "engine transparent material",
                    Some(wgpu::BlendState::ALPHA_BLENDING),
                    false,
                ),
            ],
            |device, (label, blend, depth_write)| {
                mesh_pipeline(
                    device,
                    MeshPipeline {
                        label,
                        layout,
                        module: &module,
                        target: Some((HDR_FORMAT, blend)),
                        depth_write,
                        masked: false,
                        uv2,
                        entry: "vs_main",
                    },
                )
            },
        );
        Ok((opaque?, transparent?))
    };
    compile().context("creating the material pipeline")
}

/// The pipeline layouts of the shadow and prepass pipelines.
fn pass_layouts(
    device: &wgpu::Device,
    layouts: &PipelineLayouts,
    shadow_layout: &wgpu::BindGroupLayout,
    coverage: &wgpu::BindGroupLayout,
) -> (wgpu::PipelineLayout, wgpu::PipelineLayout) {
    let shadow = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("engine shadow layout"),
        bind_group_layouts: &[
            Some(&layouts.view),
            Some(shadow_layout),
            Some(coverage),
            Some(&layouts.instances),
        ],
        immediate_size: 0,
    });
    let prepass = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("engine prepass layout"),
        bind_group_layouts: &[
            Some(&layouts.view),
            None,
            Some(coverage),
            Some(&layouts.instances),
        ],
        immediate_size: 0,
    });
    (shadow, prepass)
}

/// The shadow, motion, normals, occluder-depth and diagnostic modules.
fn pass_modules(device: &wgpu::Device) -> Result<[wgpu::ShaderModule; 5]> {
    let composer = ShaderComposer::new();
    scoped(device, || {
        Ok([
            module(device, "engine shadow", &composer.compose(SHADOW_WGSL)?),
            module(device, "engine motion", &composer.compose(MOTION_WGSL)?),
            module(device, "engine normals", &composer.compose(NORMALS_WGSL)?),
            module(
                device,
                "engine hiz depth",
                &composer.compose(include_str!("../../wgsl/hiz_depth.wgsl"))?,
            ),
            module(
                device,
                "engine hiz diagnostic",
                &composer.compose(include_str!("../../wgsl/hiz_diagnostic.wgsl"))?,
            ),
        ])
    })
}

pub(super) fn pass_pipelines(
    device: &wgpu::Device,
    layouts: &PipelineLayouts,
    shadow_layout: &wgpu::BindGroupLayout,
    coverage: &wgpu::BindGroupLayout,
    solid_depth: Option<&wgpu::RenderPipeline>,
) -> Result<PassPipelines> {
    // Keep group 2 present in both variants. Dropping it invalidates the
    // Vulkan descriptor set at group 3 even when the instance data is unchanged.
    let masked = solid_depth.is_some();
    let (shadow_pipeline_layout, prepass_layout) =
        pass_layouts(device, layouts, shadow_layout, coverage);
    let modules = pass_modules(device)?;
    let [
        shadow_module,
        motion_module,
        normals_module,
        occluder_module,
        diagnostic_module,
    ] = &modules;
    let prepass = |label, module, target| MeshPipeline {
        label,
        layout: &prepass_layout,
        module,
        target,
        depth_write: true,
        masked,
        uv2: false,
        entry: "vs_main",
    };
    let motion = |entry| {
        mesh_pipeline(
            device,
            MeshPipeline {
                entry,
                ..prepass("engine motion", motion_module, Some((MOTION_FORMAT, None)))
            },
        )
    };
    let jobs: [&(dyn Fn() -> wgpu::RenderPipeline + Sync); 7] = [
        &|| {
            mesh_pipeline(
                device,
                MeshPipeline {
                    layout: &shadow_pipeline_layout,
                    entry: if masked { "vs_masked" } else { "vs_main" },
                    ..prepass("engine shadow", shadow_module, None)
                },
            )
        },
        &|| motion("vs_main"),
        &|| motion("vs_deformed"),
        &|| motion("vs_reset"),
        &|| {
            mesh_pipeline(
                device,
                prepass(
                    "engine normals",
                    normals_module,
                    Some((NORMALS_FORMAT, None)),
                ),
            )
        },
        &|| match solid_depth {
            Some(solid) => solid.clone(),
            None => mesh_pipeline(device, prepass("engine hiz depth", occluder_module, None)),
        },
        &|| diagnostic_pipeline(device, &prepass_layout, diagnostic_module, masked),
    ];
    let [
        shadow,
        motion,
        deformed,
        reset_motion,
        normals,
        occluder_depth,
        diagnostic,
    ] = create_concurrently(device, jobs, |_, create| create());
    Ok(PassPipelines {
        shadow: shadow?,
        motion: motion?,
        deformed: deformed?,
        reset_motion: reset_motion?,
        normals: normals?,
        occluder_depth: occluder_depth?,
        diagnostic: diagnostic?,
    })
}

impl MeshRenderer {
    pub fn new(gpu: &GpuContext, layouts: &PipelineLayouts) -> Result<Self> {
        let device = &gpu.device;
        let (pipeline_layout, indirect_pipeline_layout) = material_layouts(device, layouts);
        let (shadow_layout, shadow_index) = shadow_indices(gpu);
        let mask_layout = super::cutout::layout(device);
        let solid = pass_pipelines(device, layouts, &shadow_layout, &mask_layout, None)?;
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("engine nearest clamp sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let white = GpuTexture::rgba8(device, &gpu.queue, "engine white", [1, 1], &[255; 4])?;
        Ok(Self {
            pipeline_layout,
            indirect_pipeline_layout,
            batching: true,
            incremental: false,
            uniform_alignment: device.limits().min_uniform_buffer_offset_alignment,
            black_cube: None,
            black_lightmap: None,
            programs: std::array::from_fn(|_| HashMap::new()),
            next_program: 1,
            sources: SourceCache::new(LIT_WGSL),
            clear_guides: [None, None],
            solid,
            solid_group: super::cutout::solid_group(device, &mask_layout, &white.view, &sampler),
            mask_layout,
            cutout: None,
            shadow_layout,
            shadow_index,
            sampler,
            neutral_map: crate::resources::map_support(&device.limits())
                .then(|| crate::GpuMaterialMap::rgba8(device, [1, 1], &[255; 4]))
                .transpose()?,
            white,
        })
    }

    /// Compile (or reuse) the program of the material source with id `id`
    /// (`source` is its text, `None` for the built-in one). Invalid shaders
    /// fail here, before anything is submitted.
    pub(super) fn program(
        &mut self,
        gpu: &GpuContext,
        source: Option<&str>,
        id: u64,
        variant: ProgramVariant,
        lightmapped: bool,
        geometry: bool,
    ) -> Result<u64> {
        let indirect = variant.indirect;
        let slot = if geometry {
            variant.geometry_slot()
        } else {
            variant.cache_slot(lightmapped)
        };
        let layout = if indirect {
            self.indirect_pipeline_layout.as_ref()
        } else {
            Some(&self.pipeline_layout)
        };
        let clear = &mut self.clear_guides[usize::from(indirect)];
        if variant.guides && source.is_some() && clear.is_none() {
            let layout = layout.context("indirect material layout unavailable")?;
            *clear = Some(clear_guide_pipeline(&gpu.device, layout)?);
        }
        let prepare = |program: &mut Program| -> Result<()> {
            if source.is_none() {
                let layout = layout.context("indirect material layout unavailable")?;
                let compile = |output| {
                    surface_program_pipeline(&gpu.device, layout, indirect, lightmapped, output)
                };
                if variant.surface && program.surface.is_none() {
                    program.surface = Some(compile(SurfaceOutput::Specular)?);
                }
                if variant.guides && program.guides.is_none() {
                    program.guides = Some(compile(SurfaceOutput::Diffuse)?);
                }
            }
            Ok(())
        };
        if let Some(program) = self.programs[slot].get_mut(&id) {
            prepare(program)?;
            return Ok(program.id);
        }
        // Only the frame's own source can fail for reasons of its text.
        let custom = !geometry && !lightmapped && source.is_some();
        let remembered = self.sources.get_mut(id).filter(|_| custom);
        if let Some(error) =
            remembered.and_then(|(_, failed)| failed[usize::from(indirect)].as_ref())
        {
            return Err(error.replay());
        }
        let compile = || -> Result<_> {
            let composed = program_source(&gpu.device, source, indirect, lightmapped, geometry)?;
            let layout = layout.context("indirect material layout unavailable")?;
            material_pipelines(&gpu.device, layout, &composed, lightmapped || geometry)
        };
        let (opaque, transparent) = match compile() {
            Ok(pipelines) => pipelines,
            Err(error) => {
                if custom && let Some((_, failed)) = self.sources.get_mut(id) {
                    failed[usize::from(indirect)] = Some(error.replay());
                }
                return Err(error);
            }
        };
        let program_id = self.next_program;
        let mut program = Program {
            id: program_id,
            opaque,
            transparent,
            submerged: Default::default(),
            surface: None,
            guides: None,
        };
        prepare(&mut program)?;
        self.next_program += 1;
        self.programs[slot].insert(id, program);
        Ok(program_id)
    }

    fn by_id(&self, program: u64) -> Option<&Program> {
        self.programs
            .iter()
            .flat_map(|programs| programs.values())
            .find(|p| p.id == program)
    }

    pub(super) fn pipeline(&self, program: u64, kind: ColorPass) -> Option<&wgpu::RenderPipeline> {
        let program = self.by_id(program)?;
        Some(match kind {
            ColorPass::Opaque => &program.opaque,
            ColorPass::Transparent => &program.transparent,
            ColorPass::Submerged => program.submerged.get().unwrap_or(&program.transparent),
        })
    }

    pub(super) fn surface_pipeline(
        &self,
        program: u64,
        output: SurfaceOutput,
    ) -> Option<&wgpu::RenderPipeline> {
        self.by_id(program).and_then(|p| match output {
            SurfaceOutput::Specular => p.surface.as_ref(),
            SurfaceOutput::Diffuse => p.guides.as_ref(),
        })
    }

    #[allow(dead_code)]
    pub fn shadow_layout(&self) -> &wgpu::BindGroupLayout {
        &self.shadow_layout
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_coverage_uses_a_valid_depth_prepass_variant() {
        let source = ShaderComposer::new().compose(CLEAR_GUIDES).unwrap();
        crate::validate_wgsl(&source).unwrap();
    }
}
