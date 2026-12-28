//! CPU and GPU frame time of the reference scenes at 3840 by 2160
//! (docs/profiling.md). Needs a graphics adapter with timestamp queries.
//!
//! ```bash
//! cargo run --release -p engine-desktop --example prf_frame_gate
//! ```
//!
//! `cpu` is the time of the render call. `gpu` is the span between timestamps
//! submitted before and after it, the same upper bound as `ENGINE_FRAME_TIMING`:
//! it includes what the GPU waited for the CPU. `complete` is the time from the
//! start of the call until the GPU is idle.

#[path = "../../engine-render-pipeline/tests/support/frame_scenes.rs"]
mod frame_scenes;

use anyhow::{Context, Result, ensure};
use engine_render_pipeline::{
    DeviceFeatureRequest, GpuContext, GpuRequirements, OutputTarget, ScenePipeline,
};
use engine_render_wgpu::WgpuOptions;
use frame_scenes::{ReferenceScene, reference_scenes, target};
use std::time::{Duration, Instant};

const SIZE: [u32; 2] = [3840, 2160];
const WARM_UP_FRAMES: usize = 16;
const FRAMES: usize = 120;
/// Bytes of the begin and end timestamps.
const QUERY_BYTES: u64 = 2 * wgpu::QUERY_SIZE as u64;

struct Timer {
    queries: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    readback: wgpu::Buffer,
}

impl Timer {
    fn new(gpu: &GpuContext) -> Self {
        let buffer = |usage| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("frame report timestamps"),
                size: QUERY_BYTES,
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            queries: gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("frame report"),
                ty: wgpu::QueryType::Timestamp,
                count: 2,
            }),
            resolve: buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            readback: buffer(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ),
        }
    }

    fn timestamp(&self, gpu: &GpuContext, query: u32) {
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.write_timestamp(&self.queries, query);
        if query == 1 {
            encoder.resolve_query_set(&self.queries, 0..2, &self.resolve, 0);
            encoder.copy_buffer_to_buffer(&self.resolve, 0, &self.readback, 0, QUERY_BYTES);
        }
        gpu.queue.submit([encoder.finish()]);
    }

    /// The GPU span between the two timestamps. Waits for the GPU.
    fn read(&self, gpu: &GpuContext) -> Result<Duration> {
        let slice = self.readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
        let ticks = {
            let bytes = slice.get_mapped_range()?;
            let (begin, rest) = bytes.split_first_chunk::<8>().context("begin timestamp")?;
            let end = rest.first_chunk::<8>().context("end timestamp")?;
            u64::from_ne_bytes(*end)
                .checked_sub(u64::from_ne_bytes(*begin))
                .context("the GPU clock ran backwards")?
        };
        self.readback.unmap();
        let nanos = ticks as f64 * f64::from(gpu.queue.get_timestamp_period());
        Ok(Duration::from_nanos(nanos as u64))
    }
}

/// Median and 95th percentile in milliseconds.
fn percentiles(times: &mut [Duration]) -> (f64, f64) {
    times.sort_unstable();
    let at = |percent: usize| times[(times.len() - 1) * percent / 100].as_secs_f64() * 1e3;
    (at(50), at(95))
}

fn report(gpu: &GpuContext, output: &OutputTarget, scene: &ReferenceScene) -> Result<()> {
    let mut pipeline = ScenePipeline::new(gpu.clone())?;
    for _ in 0..WARM_UP_FRAMES {
        scene.render(&mut pipeline, output)?;
        gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
    }
    let timer = Timer::new(gpu);
    let (mut cpu, mut spans, mut complete) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..FRAMES {
        timer.timestamp(gpu, 0);
        let start = Instant::now();
        scene.render(&mut pipeline, output)?;
        cpu.push(start.elapsed());
        timer.timestamp(gpu, 1);
        gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
        complete.push(start.elapsed());
        spans.push(timer.read(gpu)?);
    }
    gpu.check_errors()?;
    let (cpu, spans, complete) = (
        percentiles(&mut cpu),
        percentiles(&mut spans),
        percentiles(&mut complete),
    );
    println!(
        "{:<16} cpu {:8.3} / {:8.3}  gpu {:8.3} / {:8.3}  complete {:8.3} / {:8.3}",
        scene.name, cpu.0, cpu.1, spans.0, spans.1, complete.0, complete.1
    );
    Ok(())
}

fn main() -> Result<()> {
    let timing = wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
    let requirements = GpuRequirements::default()
        .with(DeviceFeatureRequest::new("frame report").require(timing))?;
    let gpu = GpuContext::headless_with_options(&WgpuOptions {
        requirements,
        ..Default::default()
    })?;
    let info = gpu.adapter.get_info();
    ensure!(
        info.device_type != wgpu::DeviceType::Cpu,
        "{} is a software adapter; its times say nothing about the engine",
        info.name
    );
    println!(
        "adapter {} ({:?}), {} x {}, {FRAMES} frames, median / p95 in ms{}",
        info.name,
        info.backend,
        SIZE[0],
        SIZE[1],
        if cfg!(debug_assertions) {
            ", DEBUG BUILD: use --release"
        } else {
            ""
        }
    );
    let output = target(&gpu, SIZE);
    for scene in reference_scenes(&gpu, SIZE)? {
        report(&gpu, &output, &scene)?;
    }
    Ok(())
}
