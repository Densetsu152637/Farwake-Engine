//! Fails when the CPU work of a frame grows: shader compositions, heap
//! allocations, draw calls and instances of the reference scenes, compared with
//! the committed [`BASELINE`]. Runs on wgpu's noop backend, so it needs no
//! graphics adapter and never skips. docs/profiling.md says how to update the
//! baseline.
//!
//! The allocation counter is per thread and the composition counter is per
//! process: only one test of this file may compose shaders.

#[path = "support/frame_scenes.rs"]
mod frame_scenes;

use engine_render_pipeline::shader::composition_count;
use engine_render_pipeline::{GpuContext, ScenePipeline, ShaderComposer};
use engine_render_wgpu::WgpuOptions;
use frame_scenes::{ReferenceScene, SCENE_NAMES, reference_scenes, target};
use std::hint::black_box;

/// Output size of the gate; the counts do not measure pixels.
const SIZE: [u32; 2] = [640, 360];
/// Frames rendered before counting, so that pipelines, targets and history exist.
const WARM_UP_FRAMES: usize = 4;
/// Frames counted.
const FRAMES: usize = 8;

/// The work of one reference scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Counts {
    /// Shader compositions from creating the pipeline to the last warm-up frame.
    setup_compositions: u64,
    /// Shader compositions of the counted frames together.
    frame_compositions: u64,
    /// Most draw calls of one counted frame.
    draw_calls: usize,
    /// Most instances of one counted frame.
    instances: usize,
    /// Fewest heap allocations of the rendering thread in one counted frame, so
    /// that a one-off growth of a map does not count.
    frame_allocations: u64,
}

/// The committed counts per scene. A count above its baseline fails. `None` fails
/// too: it marks a scene whose counts were never recorded.
const BASELINE: [(&str, Option<Counts>); 3] = [
    ("instanced", None),
    ("lit-shadows", None),
    ("screen-effects", None),
];

/// One line per count of `measured` that is above `baseline`.
fn growth(baseline: Counts, measured: Counts) -> Vec<String> {
    let pairs = [
        (
            "setup_compositions",
            baseline.setup_compositions,
            measured.setup_compositions,
        ),
        (
            "frame_compositions",
            baseline.frame_compositions,
            measured.frame_compositions,
        ),
        (
            "draw_calls",
            baseline.draw_calls as u64,
            measured.draw_calls as u64,
        ),
        (
            "instances",
            baseline.instances as u64,
            measured.instances as u64,
        ),
        (
            "frame_allocations",
            baseline.frame_allocations,
            measured.frame_allocations,
        ),
    ];
    pairs
        .into_iter()
        .filter(|(_, committed, now)| now > committed)
        .map(|(name, committed, now)| format!("{name} grew from {committed} to {now}"))
        .collect()
}

/// A context on wgpu's noop backend: full API validation and shader checks on
/// the CPU, no adapter, no driver and no GPU work.
fn noop_gpu() -> GpuContext {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::NOOP,
        flags: wgpu::InstanceFlags::empty(),
        backend_options: wgpu::BackendOptions {
            noop: wgpu::NoopBackendOptions::enabled(),
            ..Default::default()
        },
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    pollster::block_on(GpuContext::request_with_options(
        instance,
        None,
        &WgpuOptions::default(),
    ))
    .expect("the noop backend needs no adapter; the gate cannot count without it")
}

/// Fail instead of passing on zero counts when a counter is not working.
fn assert_counters_count() {
    let allocations = allocation_counter::measure(|| {
        black_box(Vec::<u8>::with_capacity(black_box(64)));
    });
    assert!(
        allocations.count_total >= 1,
        "the counting allocator is not installed; the gate cannot count allocations"
    );
    let before = composition_count();
    ShaderComposer::new()
        .compose("const ONE: u32 = 1u;")
        .expect("a module without imports composes");
    assert_eq!(
        composition_count() - before,
        1,
        "shader compositions are not counted"
    );
}

/// Block until the submitted work has finished and its callbacks have run.
fn wait(gpu: &GpuContext) {
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("finished noop work");
}

fn measure(gpu: &GpuContext, scene: &ReferenceScene) -> Counts {
    let output = target(gpu, SIZE);
    let before_setup = composition_count();
    let mut pipeline = ScenePipeline::new(gpu.clone()).expect("scene pipeline");
    for _ in 0..WARM_UP_FRAMES {
        scene.render(&mut pipeline, &output).expect("warm-up frame");
        wait(gpu);
    }
    let before_frames = composition_count();
    let mut counts = Counts {
        setup_compositions: before_frames - before_setup,
        frame_compositions: 0,
        draw_calls: 0,
        instances: 0,
        frame_allocations: u64::MAX,
    };
    for _ in 0..FRAMES {
        let mut report = None;
        let allocations = allocation_counter::measure(|| {
            report = Some(scene.render(&mut pipeline, &output));
        });
        wait(gpu);
        let report = report.expect("measured frame").expect("rendered frame");
        assert!(!report.aborted, "{}: the frame was aborted", scene.name);
        counts.draw_calls = counts.draw_calls.max(report.draw_calls);
        counts.instances = counts.instances.max(report.instances);
        counts.frame_allocations = counts.frame_allocations.min(allocations.count_total);
    }
    counts.frame_compositions = composition_count() - before_frames;
    gpu.check_errors().expect("valid work");
    assert!(
        counts.setup_compositions > 0 && counts.draw_calls > 0 && counts.frame_allocations > 0,
        "{}: nothing was counted: {counts:?}",
        scene.name
    );
    counts
}

#[test]
fn frame_work_of_reference_scenes_does_not_grow_past_the_baseline() {
    assert_counters_count();
    let gpu = noop_gpu();
    let scenes = reference_scenes(&gpu, SIZE).expect("reference scenes");
    assert_eq!(scenes.len(), BASELINE.len());
    let mut failures = Vec::new();
    let mut table = String::new();
    for (scene, (name, baseline)) in scenes.iter().zip(BASELINE) {
        assert_eq!(scene.name, name, "BASELINE follows {SCENE_NAMES:?}");
        let counts = measure(&gpu, scene);
        table.push_str(&format!("    ({name:?}, Some({counts:?})),\n"));
        match baseline {
            Some(baseline) => failures.extend(
                growth(baseline, counts)
                    .into_iter()
                    .map(|line| format!("{name}: {line}")),
            ),
            None => failures.push(format!("{name}: no committed baseline")),
        }
    }
    // Shown with --nocapture, so a lower count can be committed too.
    println!("measured:\n{table}");
    assert!(
        failures.is_empty(),
        "frame work regressed:\n{}\nIf the growth is intended, replace the BASELINE rows \
         with these and say why in the commit (docs/profiling.md):\n{table}",
        failures.join("\n")
    );
}

#[test]
fn frame_gate_reports_every_count_that_grew_and_no_other() {
    let base = Counts {
        setup_compositions: 40,
        frame_compositions: 0,
        draw_calls: 10,
        instances: 100,
        frame_allocations: 50,
    };
    assert!(growth(base, base).is_empty());
    let less = Counts {
        draw_calls: 9,
        frame_allocations: 1,
        ..base
    };
    assert!(growth(base, less).is_empty());
    let more = Counts {
        setup_compositions: 41,
        frame_compositions: 1,
        draw_calls: 11,
        instances: 101,
        frame_allocations: 51,
    };
    assert_eq!(growth(base, more).len(), 5);
    assert_eq!(
        growth(
            base,
            Counts {
                draw_calls: 11,
                ..base
            }
        ),
        ["draw_calls grew from 10 to 11"]
    );
}
