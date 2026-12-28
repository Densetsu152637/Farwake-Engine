//! Cloud pass GPU time and image difference at full, half and quarter cloud resolution.
//!
//! `cargo run --release -p engine-render-pipeline --example prf_cloud_quality`
//!
//! Renders fixed cloud scenes at 3840 by 2160 with `CloudSettings::downscale` 1, 2 and 4, with
//! a still and a moving camera, and prints one JSON object per line: the median GPU time of the
//! `engine.clouds` passes and the difference of the last frame's luminance from the full
//! resolution frame at the same camera. `--width`, `--height` and `--frames` change the size
//! and the number of measured frames. See docs/rendering-clouds.md.
//!
//! The time is taken between two empty compute passes that write a timestamp, registered as
//! features before and after `engine.clouds`, so the renderer needs no timing hook. An adapter
//! without `TIMESTAMP_QUERY` reports `"pass_ms":null`; the differences are still measured.

use engine_render_pipeline::clouds::{
    CLOUDS_FEATURE, CloudControls, CloudFrame, CloudSettings, register_features,
};
use engine_render_pipeline::*;
use engine_render_wgpu::WgpuOptions;
use glam::{EulerRot, Mat4, Quat, Vec3};

/// The downscales measured, full resolution first: it is the reference of the others.
pub const DOWNSCALES: [u32; 3] = [1, 2, 4];
/// Frames rendered before the measured ones; a quarter resolution history needs 16.
const WARM_UP: u32 = 16;
const FOV: f32 = 1.0;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// What one run measures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub size: [u32; 2],
    pub frames: u32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            size: [3840, 2160],
            frames: 32,
        }
    }
}

impl Options {
    /// The options of the command line after the program name.
    pub fn parse(args: &[&str]) -> BoxResult<Self> {
        let mut options = Self::default();
        let mut rest = args.iter();
        while let Some(&name) = rest.next() {
            let value: u32 = rest
                .next()
                .ok_or_else(|| format!("{name} needs a value"))?
                .parse()?;
            if value == 0 {
                return Err(format!("{name} must be at least 1").into());
            }
            match name {
                "--width" => options.size[0] = value,
                "--height" => options.size[1] = value,
                "--frames" => options.frames = value,
                _ => return Err(format!("unknown argument {name}").into()),
            }
        }
        Ok(options)
    }
}

/// One scene, camera motion and downscale.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub scene: &'static str,
    pub moving: bool,
    pub downscale: u32,
    /// Median GPU time of the cloud passes; `None` without `TIMESTAMP_QUERY`.
    pub pass_ms: Option<f64>,
    /// Mean absolute luminance difference from full resolution (linear HDR).
    pub mean_difference: f64,
    /// Largest absolute luminance difference from full resolution.
    pub max_difference: f64,
}

impl Row {
    pub fn json(&self) -> String {
        let time = self
            .pass_ms
            .map_or_else(|| "null".into(), |ms| format!("{ms:.4}"));
        format!(
            r#"{{"scene":"{}","camera":"{}","downscale":{},"pass_ms":{time},"mean_difference":{:.6},"max_difference":{:.6}}}"#,
            self.scene,
            if self.moving { "moving" } else { "still" },
            self.downscale,
            self.mean_difference,
            self.max_difference,
        )
    }
}

/// Two timestamps around the cloud passes.
#[derive(Clone)]
struct Timer {
    queries: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    readback: wgpu::Buffer,
}

enum Marker {
    Start(Timer),
    End(Timer),
}

impl PipelineFeature for Marker {
    fn descriptor(&self) -> FeatureDescriptor {
        match self {
            Self::Start(_) => FeatureDescriptor::new("measure.start", Stage::OpaqueEffects)
                .after(names::SSR)
                .before(CLOUDS_FEATURE),
            Self::End(_) => {
                FeatureDescriptor::new("measure.end", Stage::OpaqueEffects).after(CLOUDS_FEATURE)
            }
        }
    }

    fn encode(&mut self, ctx: &mut FeatureContext<'_>) -> BoxResult<()> {
        let (timer, beginning, end) = match self {
            Self::Start(timer) => (timer, None, Some(0)),
            Self::End(timer) => (timer, Some(1), None),
        };
        drop(
            ctx.encoder
                .begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("cloud timer"),
                    timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
                        query_set: &timer.queries,
                        beginning_of_pass_write_index: beginning,
                        end_of_pass_write_index: end,
                    }),
                }),
        );
        if beginning.is_some() {
            ctx.encoder
                .resolve_query_set(&timer.queries, 0..2, &timer.resolve, 0);
            ctx.encoder
                .copy_buffer_to_buffer(&timer.resolve, 0, &timer.readback, 0, 16);
        }
        Ok(())
    }
}

impl Timer {
    fn install(gpu: &GpuContext, pipeline: &mut ScenePipeline) -> BoxResult<Option<Self>> {
        if !gpu
            .device
            .features()
            .contains(wgpu::Features::TIMESTAMP_QUERY)
        {
            return Ok(None);
        }
        let buffer = |usage| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("cloud timing"),
                size: 16,
                usage,
                mapped_at_creation: false,
            })
        };
        let timer = Self {
            queries: gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("cloud timestamps"),
                ty: wgpu::QueryType::Timestamp,
                count: 2,
            }),
            resolve: buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            readback: buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST),
        };
        pipeline.register(Marker::Start(timer.clone()))?;
        pipeline.register(Marker::End(timer.clone()))?;
        Ok(Some(timer))
    }

    fn milliseconds(&self, gpu: &GpuContext) -> BoxResult<f64> {
        let slice = self.readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        gpu.wait_idle()?;
        rx.recv()??;
        let ticks = {
            let bytes = slice.get_mapped_range()?;
            bytemuck::pod_read_unaligned::<[u64; 2]>(&bytes)
        };
        self.readback.unmap();
        let delta = ticks[1].checked_sub(ticks[0]).ok_or("invalid timestamps")?;
        Ok(delta as f64 * f64::from(gpu.queue.get_timestamp_period()) / 1.0e6)
    }
}

#[derive(Clone, Copy)]
struct Scene {
    name: &'static str,
    settings: CloudSettings,
    /// Unlit pillars in front of the clouds, whose edges the upsampling has to keep.
    pillars: bool,
}

fn scenes() -> [Scene; 2] {
    let layer = CloudSettings {
        coverage: 0.55,
        noise_seed: 5,
        ..Default::default()
    };
    [
        Scene {
            name: "sky",
            settings: layer,
            pillars: false,
        },
        Scene {
            name: "pillars",
            settings: CloudSettings {
                coverage: 0.7,
                ..layer
            },
            pillars: true,
        },
    ]
}

fn pillars(gpu: &GpuContext) -> BoxResult<Vec<SceneMesh<'static>>> {
    const IDS: [&str; 5] = ["pillar0", "pillar1", "pillar2", "pillar3", "pillar4"];
    let vertex = |x: f32, y: f32| EngineVertex {
        position: [x, y, 0.0],
        uv: [0.0; 2],
        color: [1.0; 4],
        normal: [0.0, 0.0, 1.0],
    };
    let mesh = GpuMesh::from_engine_vertices(
        &gpu.device,
        "pillar",
        &[
            vertex(-0.5, 0.0),
            vertex(0.5, 0.0),
            vertex(0.5, 1.0),
            vertex(-0.5, 1.0),
        ],
        &[0, 1, 2, 0, 2, 3],
    )?;
    Ok(IDS
        .into_iter()
        .enumerate()
        .map(|(index, id)| {
            let at = index as f32 - 2.0;
            SceneMesh {
                id,
                mesh: mesh.clone(),
                world_from_local: Mat4::from_translation(Vec3::new(at * 40.0, 0.0, -150.0))
                    * Mat4::from_scale(Vec3::new(3.0 + index as f32, 60.0 + at * at * 10.0, 1.0)),
                shader: None,
                params: MaterialParams {
                    tint: [0.05, 0.05, 0.05, 1.0],
                    unlit: true,
                    ..Default::default()
                },
                base_color: None,
                metallic_roughness: None,
                normal_map: None,
                emissive_map: None,
                occlusion_map: None,
                lightmap: None,
            }
        })
        .collect())
}

struct Bench {
    gpu: GpuContext,
    pipeline: ScenePipeline,
    clouds: CloudControls,
    timer: Option<Timer>,
    target: OutputTarget,
    size: [u32; 2],
    next_view: u64,
}

impl Bench {
    fn new(size: [u32; 2]) -> BoxResult<Self> {
        let timing =
            DeviceFeatureRequest::new("cloud timing").prefer(wgpu::Features::TIMESTAMP_QUERY);
        let gpu = GpuContext::headless_with_options(&WgpuOptions {
            requirements: GpuRequirements::default().with(timing)?,
            ..Default::default()
        })?;
        let mut pipeline = ScenePipeline::new(gpu.clone())?;
        let clouds = CloudControls::default();
        let mut registry = FeatureRegistry::default();
        register_features(&mut registry, &clouds)?;
        pipeline.add_features(registry)?;
        let timer = Timer::install(&gpu, &mut pipeline)?;
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cloud measurement output"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let target = OutputTarget {
            view: texture.create_view(&Default::default()),
            format: FORMAT,
            size,
            viewport: Viewport::full(size),
        };
        Ok(Self {
            gpu,
            pipeline,
            clouds,
            timer,
            target,
            size,
            next_view: 0,
        })
    }

    /// Render the warm-up and measured frames of one camera path. Returns the median pass
    /// time and the last frame.
    fn run(
        &mut self,
        scene: Scene,
        moving: bool,
        downscale: u32,
        frames: u32,
    ) -> BoxResult<(Option<f64>, HdrImage)> {
        // A new view starts without a history.
        let id = ViewId(self.next_view);
        self.next_view += 1;
        let meshes = if scene.pillars {
            pillars(&self.gpu)?
        } else {
            Vec::new()
        };
        let settings = CloudSettings {
            downscale,
            ..scene.settings
        };
        let lights = LightList {
            lights: vec![Light::directional(
                Vec3::new(-0.3, -0.7, 0.5).normalize(),
                Vec3::ONE,
                3.0,
            )],
        };
        let projection = glam::camera::rh::proj::directx::perspective(
            FOV,
            self.size[0] as f32 / self.size[1] as f32,
            1.0,
            2.0e5,
        );
        let mut times = Vec::new();
        for frame in 0..WARM_UP + frames {
            let step = if moving { frame as f32 } else { 0.0 };
            let camera = Vec3::new(step * 2.0, 2.0, 0.0);
            let turn = Quat::from_euler(EulerRot::YXZ, step * 0.003, 0.3, 0.0);
            let mut view = ViewData::new(
                id,
                Mat4::from_rotation_translation(turn, camera),
                projection,
                self.size,
                self.size,
            )?;
            view.ambient = Vec3::splat(0.2);
            view.features.set(CLOUDS_FEATURE, true);
            let time = f64::from(frame) / 60.0;
            self.clouds.set(
                id,
                Some(CloudFrame::new(
                    settings,
                    camera.as_dvec3().to_array(),
                    time,
                )?),
            )?;
            self.pipeline.render_view(
                &SceneFrame {
                    view: &view,
                    meshes: &meshes,
                    lights: &lights,
                    world: None,
                },
                &self.target,
                &mut NoHost,
            )?;
            if let Some(timer) = &self.timer {
                let milliseconds = timer.milliseconds(&self.gpu)?;
                if frame >= WARM_UP {
                    times.push(milliseconds);
                }
            }
        }
        self.gpu.check_errors()?;
        let image = self.pipeline.read_scene_hdr(id)?;
        self.pipeline.forget_view(id);
        times.sort_by(f64::total_cmp);
        Ok((times.get(times.len() / 2).copied(), image))
    }
}

/// Mean and largest absolute luminance difference of two images of one size.
fn difference(a: &HdrImage, b: &HdrImage) -> BoxResult<(f64, f64)> {
    if a.size != b.size || a.pixels.is_empty() {
        return Err("images of different or zero size".into());
    }
    let luma = |p: &[f32; 4]| {
        0.2126 * f64::from(p[0]) + 0.7152 * f64::from(p[1]) + 0.0722 * f64::from(p[2])
    };
    let mut sum = 0.0;
    let mut largest = 0.0f64;
    for (p, q) in a.pixels.iter().zip(&b.pixels) {
        let difference = (luma(p) - luma(q)).abs();
        sum += difference;
        largest = largest.max(difference);
    }
    Ok((sum / a.pixels.len() as f64, largest))
}

/// Measure every scene, camera motion and downscale.
pub fn measure(options: Options) -> BoxResult<Vec<Row>> {
    let mut bench = Bench::new(options.size)?;
    eprintln!("adapter: {}", bench.gpu.adapter.get_info().name);
    let mut rows = Vec::new();
    for scene in scenes() {
        for moving in [false, true] {
            let mut reference = None;
            for downscale in DOWNSCALES {
                let (pass_ms, image) = bench.run(scene, moving, downscale, options.frames)?;
                let full = reference.get_or_insert_with(|| image.clone());
                let (mean_difference, max_difference) = difference(&image, full)?;
                rows.push(Row {
                    scene: scene.name,
                    moving,
                    downscale,
                    pass_ms,
                    mean_difference,
                    max_difference,
                });
            }
        }
    }
    Ok(rows)
}

/// The whole command: parse the arguments, measure and print the rows.
pub fn run(args: &[&str]) -> BoxResult<Vec<Row>> {
    let rows = measure(Options::parse(args)?)?;
    for row in &rows {
        println!("{}", row.json());
    }
    Ok(rows)
}

#[allow(dead_code)] // The graphics test includes this file and calls `run`.
fn main() -> BoxResult<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    run(&args).map(drop)
}
