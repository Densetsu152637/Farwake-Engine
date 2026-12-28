//! Capture only the transparent fragments behind a visible refracting surface.
//! The real depth receives the nearest surface. The immutable opaque depth
//! rejects anything behind a solid. The normal passes then draw the foreground.
use super::FeatureContext;
use crate::builtin::mesh::{MeshRenderer, MeshViewState, SceneMesh};
use crate::error::{Context, Error, Result, bail, ensure};
use crate::lighting::LightingRenderer;
use crate::particles::{ParticleSelection, ParticleShared};
use crate::targets::{DEPTH_FORMAT, FrameTargets, HDR_FORMAT, Target};

type MeshDraws<'a> = (&'a MeshRenderer, &'a MeshViewState, &'a [SceneMesh<'a>]);

#[derive(Clone, Copy)]
pub(crate) struct TransparentDraws<'a> {
    pub(crate) lighting: &'a LightingRenderer,
    pub(crate) mesh: Option<MeshDraws<'a>>,
    pub(crate) particles: Option<&'a ParticleShared>,
}

pub(crate) struct Capture {
    pub(crate) particles: Option<ParticleSelection>,
}

const SURFACE_USAGE: wgpu::TextureUsages =
    wgpu::TextureUsages::RENDER_ATTACHMENT.union(wgpu::TextureUsages::TEXTURE_BINDING);

/// Three unorm byte planes pack depth and optical coefficients. A single
/// sampled array fits even with a fully populated indirect material layout.
pub(crate) struct Targets {
    bytes: u64,
    surface: wgpu::TextureView,
    layers: [wgpu::TextureView; 3],
    color: Target,
}

// Three RGBA8 planes and a single RGBA16F colour attachment per pixel.
fn split_bytes([width, height]: [u32; 2]) -> Result<u64> {
    let pixels = u64::from(width) * u64::from(height);
    pixels
        .checked_mul(3 * 4 + 8)
        .context("refraction texture size overflow")
}

impl FrameTargets {
    /// Texture payload retained by this view for transparent refraction.
    #[must_use]
    pub fn refraction_bytes(&self) -> u64 {
        self.refraction.as_ref().map_or(0, |s| s.bytes)
    }
}

impl Targets {
    /// Validate even a reused allocation against a changed host budget.
    /// Capture OOM in addition to the ordinary validation/internal scopes.
    fn prepare(
        slot: &mut Option<Self>,
        device: &wgpu::Device,
        size: [u32; 2],
        budget: u64,
    ) -> Result<()> {
        let bytes = split_bytes(size)?;
        if bytes > budget {
            *slot = None;
            bail!("refraction needs {bytes} bytes, view budget is {budget}");
        }
        if slot.is_none() {
            let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
            let created = crate::scoped(device, || Ok(Self::new(device, size, bytes)));
            if let Some(error) = pollster::block_on(memory.pop()) {
                return Err(Error::Fault(format!(
                    "allocating {bytes} bytes for refraction: {error}"
                )));
            }
            *slot = Some(created?);
        }
        Ok(())
    }

    fn new(device: &wgpu::Device, size: [u32; 2], bytes: u64) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("refraction surface"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 3,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: SURFACE_USAGE,
            view_formats: &[],
        });
        let layers = [0, 1, 2].map(|base_array_layer| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer,
                array_layer_count: Some(1),
                ..Default::default()
            })
        });
        Self {
            bytes,
            surface: texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            }),
            layers,
            color: Target::new(
                device,
                "submerged transparency",
                size,
                HDR_FORMAT,
                SURFACE_USAGE | wgpu::TextureUsages::COPY_SRC,
            ),
        }
    }

    fn mark(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        depth: &wgpu::TextureView,
        glass: bool,
        draw: impl FnOnce(&mut wgpu::RenderPass<'_>, bool),
    ) {
        let [depth_bits, rg, b] = self.layers.each_ref().map(|view| Some(clear(view)));
        let layers = [depth_bits, rg, b, glass.then(|| clear(&self.color.view))];
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("refraction surface"),
            color_attachments: &layers[..if glass { 4 } else { 3 }],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(load_depth()),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        draw(&mut pass, glass);
    }
}

fn load_depth() -> wgpu::Operations<f32> {
    wgpu::Operations {
        load: wgpu::LoadOp::Load,
        store: wgpu::StoreOp::Store,
    }
}

fn clear(view: &wgpu::TextureView) -> wgpu::RenderPassColorAttachment<'_> {
    wgpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: wgpu::Operations {
            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
            store: wgpu::StoreOp::Store,
        },
    }
}

impl FeatureContext<'_> {
    /// Draw the submerged parts of enabled mesh and particle batches into a
    /// premultiplied HDR layer. Call once before normal transparent draws.
    /// `opaque_depth` is a renderable copy of the current scene depth.
    /// `mark` writes the nearest surface to scene depth and three RGBA8
    /// attachments (packed depth + 1, half-float absorption RG and B).
    /// A true second argument requests a fourth RGBA16F output, the background
    /// before foreground air but after absorption, for refracting glass.
    /// The callback is skipped and `None` returned when no draws qualify.
    ///
    /// # Errors
    /// Returns an error outside the transparent stage, on a duplicate capture,
    /// incompatible depth input, allocation above `budget` bytes or failure
    /// preparing the selected draws. No separator depth is written on these errors.
    pub fn capture_transparency(
        &mut self,
        opaque_depth: &wgpu::TextureView,
        budget: u64,
        mark: impl FnOnce(&mut wgpu::RenderPass<'_>, bool),
    ) -> Result<Option<wgpu::TextureView>> {
        let inputs = self
            .transparent
            .context("refraction requires the transparent stage")?;
        ensure!(
            self.io.refraction.is_none(),
            "duplicate transparency capture"
        );
        let mesh = inputs.mesh.filter(|(_, state, _)| state.has_transparent());
        let particles = inputs
            .particles
            .map(|shared| shared.prepare_refraction(self))
            .transpose()?
            .flatten();
        if mesh.is_none() && particles.is_none() {
            return Ok(None);
        }
        let device = &self.gpu.device;
        let targets = self
            .io
            .targets
            .as_mut()
            .context("missing scene for refraction")?;
        let copy = opaque_depth.texture();
        ensure!(
            copy.size() == targets.depth.texture.size()
                && copy.format() == DEPTH_FORMAT
                && copy.sample_count() == 1
                && targets.depth.texture.sample_count() == 1
                && copy.usage().contains(SURFACE_USAGE)
                && copy != &targets.depth.texture,
            "refraction needs a distinct, single-sampled render-size depth copy"
        );
        let size = targets.render_size;
        Targets::prepare(&mut targets.refraction, device, size, budget)?;
        if let Some((renderer, state, meshes)) = mesh {
            renderer.prepare_submerged(device, state, meshes)?;
        }
        let scratch = targets
            .refraction
            .as_ref()
            .context("missing prepared refraction targets")?;
        // Temporarily reuse the still-empty overlay for the corrected glass
        // background. The packed snapshot keeps the unmodified opaque depth.
        let glass = mesh
            .map(|(_, state, _)| state)
            .filter(|state| state.glass_snapshot_active());
        scratch.mark(self.encoder, &targets.depth.view, glass.is_some(), mark);
        if let Some(state) = glass {
            state.capture_glass_color(self.encoder, &scratch.color.texture);
        }
        let group = self
            .shadows
            .context("missing refraction lighting")?
            .refraction_group(device, self.layouts, inputs.lighting, &scratch.surface);
        let read_only = self
            .gpu
            .adapter
            .get_downlevel_capabilities()
            .flags
            .contains(wgpu::DownlevelFlags::READ_ONLY_DEPTH_STENCIL);
        let mut pass = self.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("submerged transparency"),
            color_attachments: &[Some(clear(&scratch.color.view))],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: opaque_depth,
                depth_ops: (!read_only).then(load_depth),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        if let Some((renderer, state, _)) = mesh {
            *self.stats += renderer.draw_submerged(&mut pass, &group, state);
        }
        if let (Some(shared), Some(selected)) = (inputs.particles, particles) {
            pass.set_bind_group(0, &group, &[]);
            *self.stats += shared.draw_refracted(&mut pass, selected, opaque_depth)?;
        }
        drop(pass);
        if let Some(state) = glass {
            state.capture_glass_color(
                self.encoder,
                &targets.scene_color(self.io.scene_index).texture,
            );
        }
        self.io.refraction = Some(Capture { particles });
        Ok(Some(scratch.color.view.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::split_bytes;

    #[test]
    fn refraction_target_accounting_checks_overflow() {
        assert_eq!(split_bytes([160, 120]).unwrap(), 384_000);
        assert_eq!(split_bytes([7680, 4320]).unwrap(), 663_552_000);
        assert!(split_bytes([u32::MAX; 2]).is_err());
    }
}
