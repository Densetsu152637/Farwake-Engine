//! Fails when the CPU work of a frame grows: shader compositions, heap
//! allocations, draw calls and instances of the reference scenes, compared with
//! the committed [`BASELINE`]. Runs on wgpu's noop backend, so it needs no
//! graphics adapter and never skips. docs/profiling.md says how to update the
//! baseline.
//!
//! The allocation counter is per thread and the composition counter is per
//! process: a test of this file that composes shaders holds [`COMPOSING`].

#[path = "support/frame_scenes.rs"]
mod frame_scenes;

use engine_render_pipeline::shader::composition_count;
use engine_render_pipeline::{
    BloomSettings, GpuContext, PostSettings, Presentation, ScenePipeline, ShaderComposer, ViewData,
    ViewReport, names,
};
use engine_render_wgpu::WgpuOptions;
use frame_scenes::{ReferenceScene, SCENE_NAMES, reference_scenes, target};
use std::fmt::Display;
use std::hint::black_box;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Output size of the gate; the counts do not measure pixels.
const SIZE: [u32; 2] = [640, 360];
/// Frames rendered before counting, so that pipelines, targets and history exist.
const WARM_UP_FRAMES: usize = 4;
/// Frames counted.
const FRAMES: usize = 8;

/// Held by every test that composes shaders, so no count includes another test's.
static COMPOSING: Mutex<()> = Mutex::new(());

fn composing() -> MutexGuard<'static, ()> {
    COMPOSING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The work of one reference scene.
#[derive(Clone, Copy, Debug)]
struct Counts {
    /// Shader compositions from creating the pipeline to the last warm-up frame.
    setup_compositions: u64,
    /// Shader compositions of the counted frames together.
    frame_compositions: u64,
    /// Most draw calls of one counted frame: `ViewReport::draw_calls` and
    /// `ViewReport::fullscreen_draws` together.
    draw_calls: usize,
    /// Most instances of one counted frame.
    instances: usize,
    /// Median heap allocations of the rendering thread per counted frame.
    frame_allocations: f64,
}

/// The committed counts per scene. A count above its baseline fails. `None` fails
/// too: it marks a scene whose counts were never recorded.
const BASELINE: [(&str, Option<Counts>); 3] = [
    (
        "instanced",
        Some(Counts {
            setup_compositions: 21,
            frame_compositions: 0,
            draw_calls: 4,
            instances: 1024,
            frame_allocations: 448.0,
        }),
    ),
    (
        "lit-shadows",
        Some(Counts {
            setup_compositions: 21,
            frame_compositions: 0,
            draw_calls: 23,
            instances: 1280,
            frame_allocations: 501.0,
        }),
    ),
    (
        "screen-effects",
        Some(Counts {
            setup_compositions: 22,
            frame_compositions: 0,
            draw_calls: 34,
            instances: 112,
            frame_allocations: 663.0,
        }),
    ),
];

/// One line per count of `measured` that is above `baseline`.
fn growth(baseline: Counts, measured: Counts) -> Vec<String> {
    fn increase<T: PartialOrd + Display>(name: &str, committed: T, now: T) -> Option<String> {
        (now > committed).then(|| format!("{name} grew from {committed} to {now}"))
    }
    [
        increase(
            "setup_compositions",
            baseline.setup_compositions,
            measured.setup_compositions,
        ),
        increase(
            "frame_compositions",
            baseline.frame_compositions,
            measured.frame_compositions,
        ),
        increase("draw_calls", baseline.draw_calls, measured.draw_calls),
        increase("instances", baseline.instances, measured.instances),
        increase(
            "frame_allocations",
            baseline.frame_allocations,
            measured.frame_allocations,
        ),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Keep half allocations so one extra allocation every other frame is visible.
fn median_allocations(mut samples: [u64; FRAMES]) -> f64 {
    samples.sort_unstable();
    let lower = samples[(FRAMES - 1) / 2];
    let upper = samples[FRAMES / 2];
    f64::midpoint(lower as f64, upper as f64)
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
        frame_allocations: 0.0,
    };
    let mut samples = [0; FRAMES];
    for sample in &mut samples {
        let mut report = None;
        let allocations = allocation_counter::measure(|| {
            report = Some(scene.render(&mut pipeline, &output));
        });
        wait(gpu);
        let report = report.expect("measured frame").expect("rendered frame");
        counts.draw_calls = counts
            .draw_calls
            .max(report.draw_calls + report.fullscreen_draws);
        counts.instances = counts.instances.max(report.instances);
        *sample = allocations.count_total;
    }
    counts.frame_compositions = composition_count() - before_frames;
    counts.frame_allocations = median_allocations(samples);
    println!("{} allocations per frame: {samples:?}", scene.name);
    gpu.check_errors().expect("valid work");
    assert!(
        counts.setup_compositions > 0 && counts.draw_calls > 0 && !samples.contains(&0),
        "{}: nothing was counted: {counts:?}",
        scene.name
    );
    counts
}

#[test]
fn frame_work_of_reference_scenes_does_not_grow_past_the_baseline() {
    let _composing = composing();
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

/// The report of one frame of the screen-effects scene after `change`, past the
/// warm-up frames.
fn screen_effects_report(gpu: &GpuContext, change: fn(&mut ViewData)) -> ViewReport {
    let mut scene = reference_scenes(gpu, SIZE)
        .expect("reference scenes")
        .pop()
        .expect("screen-effects is the last reference scene");
    assert_eq!(scene.name, "screen-effects");
    change(&mut scene.view);
    let output = target(gpu, SIZE);
    let mut pipeline = ScenePipeline::new(gpu.clone()).expect("scene pipeline");
    for _ in 0..WARM_UP_FRAMES {
        scene
            .render_variant(&mut pipeline, &output)
            .expect("warm-up control");
        wait(gpu);
    }
    let report = scene
        .render_variant(&mut pipeline, &output)
        .expect("rendered frame");
    wait(gpu);
    gpu.check_errors().expect("valid work");
    assert!(!report.aborted, "the frame was aborted");
    report
}

fn without_effects(view: &mut ViewData) {
    view.post = None;
    view.ssr = None;
    view.decals.clear();
}

#[test]
fn frame_gate_counts_the_fullscreen_draws_of_each_screen_effect() {
    let _composing = composing();
    let gpu = noop_gpu();
    let draws = |change: fn(&mut ViewData)| screen_effects_report(&gpu, change).fullscreen_draws;
    // The output pass plus the two copies for late presentation.
    let presented = draws(without_effects);
    assert_eq!(presented, 3);
    // Neutral post settings only replace the output pass with the tonemap.
    assert_eq!(
        draws(|view| {
            without_effects(view);
            view.post = Some(PostSettings::default());
        }),
        presented
    );
    assert_eq!(
        draws(|view| {
            view.post = None;
            view.decals.clear();
        }),
        presented + 1,
        "SSR must add one fullscreen draw"
    );
    assert_eq!(
        draws(|view| {
            view.post = None;
            view.ssr = None;
        }),
        presented + 1,
        "the decal must add one fullscreen draw"
    );
    // Six bloom levels fit at 640 × 360. The prefilter, five downsample
    // draws and five upsample draws precede the post composite.
    assert_eq!(
        draws(|view| {
            without_effects(view);
            view.post = Some(PostSettings {
                bloom: BloomSettings {
                    enabled: true,
                    ..Default::default()
                },
                ..Default::default()
            });
        }),
        presented + 11 + 1,
        "bloom and its post composite must both count"
    );
    // Grading adds a real post composite to the tonemap, SSR and decal.
    let report = screen_effects_report(&gpu, |_| {});
    assert_eq!(report.fullscreen_draws, 6);
    let scenes = reference_scenes(&gpu, SIZE).expect("reference scenes");
    let effects = measure(&gpu, scenes.last().expect("screen-effects"));
    assert_eq!(
        effects.draw_calls,
        report.draw_calls + report.fullscreen_draws
    );
}

#[test]
fn frame_gate_requires_exact_fullscreen_counts_with_late_presentation() {
    let _composing = composing();
    let gpu = noop_gpu();
    let output = target(&gpu, SIZE);
    let mut pipeline = ScenePipeline::new(gpu.clone()).expect("scene pipeline");
    let scenes = reference_scenes(&gpu, SIZE).expect("reference scenes");
    for (mut scene, scene_draws) in scenes.into_iter().zip([1, 1, 4]) {
        let report = scene
            .render(&mut pipeline, &output)
            .expect("presented scene");
        wait(&gpu);
        let presented = scene_draws + 2;
        assert_eq!(report.fullscreen_draws, presented, "{}", scene.name);
        for fullscreen_draws in [presented - 1, presented + 1] {
            let broken = ViewReport {
                fullscreen_draws,
                ..report.clone()
            };
            let error = scene
                .validate_report(&broken)
                .expect_err("one missing or extra draw must invalidate this frame");
            assert!(error.to_string().contains("fullscreen draws"), "{error}");
        }

        // SceneOnly skips the two copies from the retained display to the
        // composite and from there to the final target.
        scene.view.presentation = Presentation::SceneOnly;
        let isolated = scene
            .render_variant(&mut pipeline, &output)
            .expect("scene-only control");
        wait(&gpu);
        assert_eq!(isolated.fullscreen_draws, scene_draws, "{}", scene.name);
        let error = scene
            .validate_report(&isolated)
            .expect_err("the reference requires late presentation");
        assert!(error.to_string().contains("fullscreen draws"), "{error}");
    }
    gpu.check_errors().expect("valid control frames");
}

#[test]
fn frame_gate_rejects_disabled_and_idle_reference_passes() {
    let _composing = composing();
    let gpu = noop_gpu();
    let output = target(&gpu, SIZE);
    let mut pipeline = ScenePipeline::new(gpu.clone()).expect("scene pipeline");
    let mut scenes = reference_scenes(&gpu, SIZE).expect("reference scenes");
    for (index, feature) in [
        (1, names::SHADOWS),
        (2, names::SHADOWS),
        (2, names::SSR),
        (2, names::POST),
        (2, names::TONEMAP),
        (2, names::DECALS),
    ] {
        let scene = &mut scenes[index];
        scene.view.features.set(feature, false);
        let error = scene
            .render(&mut pipeline, &output)
            .expect_err("a disabled pass must invalidate the reference")
            .to_string();
        wait(&gpu);
        assert!(
            error.contains(&format!("requires {feature} to run")),
            "{error}"
        );
        scene.view.features = Default::default();
    }
    let effects = &mut scenes[2];
    effects.view.ssr.as_mut().expect("SSR settings").intensity = 0.0;
    let error = effects
        .render(&mut pipeline, &output)
        .expect_err("enabled but idle SSR must invalidate the reference")
        .to_string();
    wait(&gpu);
    assert!(
        error.contains(names::SSR) && error.contains("Idle"),
        "{error}"
    );

    effects.view.ssr = Some(Default::default());
    effects.view.post = Some(PostSettings::default());
    let error = effects
        .render(&mut pipeline, &output)
        .expect_err("an enabled post pass without its composite must fail")
        .to_string();
    wait(&gpu);
    assert!(error.contains("fullscreen draws"), "{error}");
    gpu.check_errors().expect("valid control frames");
}

#[test]
fn frame_gate_rejects_a_single_frame_with_lost_geometry() {
    let _composing = composing();
    let gpu = noop_gpu();
    let output = target(&gpu, SIZE);
    let mut pipeline = ScenePipeline::new(gpu.clone()).expect("scene pipeline");
    let scenes = reference_scenes(&gpu, SIZE).expect("reference scenes");
    for (scene, expected) in scenes.iter().zip([1024, 256, 16]) {
        let report = scene
            .render(&mut pipeline, &output)
            .expect("valid workload");
        wait(&gpu);
        assert_eq!(report.draws, expected, "{}", scene.name);
        for (draw_calls, instances, draws) in [
            (0, report.instances, expected),
            (report.draw_calls, 0, expected),
            (report.draw_calls, expected - 1, expected),
            (report.draw_calls, report.instances, expected - 1),
        ] {
            let broken = ViewReport {
                draw_calls,
                instances,
                draws,
                ..report.clone()
            };
            let mut samples = [&report; FRAMES];
            samples[3] = &broken;
            let rejected: Vec<_> = samples
                .iter()
                .enumerate()
                .filter_map(|(i, sample)| scene.validate_report(sample).is_err().then_some(i))
                .collect();
            assert_eq!(rejected, [3], "{} {broken:?}", scene.name);
        }
    }
    gpu.check_errors().expect("valid reference frames");
}

#[test]
fn frame_gate_rejects_a_missing_opaque_batch_in_a_shadowed_frame() {
    let _composing = composing();
    let gpu = noop_gpu();
    let output = target(&gpu, SIZE);
    let mut pipeline = ScenePipeline::new(gpu.clone()).expect("scene pipeline");
    let scenes = reference_scenes(&gpu, SIZE).expect("reference scenes");
    let lit = &scenes[1];
    let report = lit.render(&mut pipeline, &output).expect("lit-shadows");
    wait(&gpu);
    gpu.check_errors().expect("valid shadowed frame");
    assert_eq!(report.draws, 256);
    assert_eq!(report.lighting.shadow_views, 4);
    assert_eq!(report.instances, 256 * 5); // Opaque and four sun cascades.

    // Remove one of the four opaque batches. All shadow instances remain,
    // so a floor of one instance per submitted mesh would still pass.
    let mut missing = report.clone();
    missing.draw_calls -= 1;
    missing.instances -= 64;
    assert!(missing.draw_calls > 0 && missing.instances >= missing.draws);
    let error = lit
        .validate_report(&missing)
        .expect_err("shadow work must not hide a lost opaque batch");
    assert!(error.to_string().contains("instances"), "{error}");

    // A correct draw counter alone cannot establish that every instance ran.
    missing.draw_calls = report.draw_calls;
    assert!(lit.validate_report(&missing).is_err());
    let mut no_views = report;
    no_views.lighting.shadow_views = 0;
    assert!(lit.validate_report(&no_views).is_err());
}

#[test]
fn frame_gate_detects_alternating_allocations_and_ignores_a_single_spike() {
    let base = Counts {
        setup_compositions: 1,
        frame_compositions: 0,
        draw_calls: 1,
        instances: 1,
        frame_allocations: 50.0,
    };
    let compare = |samples| {
        growth(
            base,
            Counts {
                frame_allocations: median_allocations(samples),
                ..base
            },
        )
    };
    assert!(compare([50, 50, 50, 500, 50, 50, 50, 50]).is_empty());
    assert_eq!(
        compare([50, 51, 50, 51, 50, 51, 50, 51]),
        ["frame_allocations grew from 50 to 50.5"]
    );
}

#[test]
fn frame_gate_reports_every_count_that_grew_and_no_other() {
    let base = Counts {
        setup_compositions: 40,
        frame_compositions: 0,
        draw_calls: 10,
        instances: 100,
        frame_allocations: 50.0,
    };
    assert!(growth(base, base).is_empty());
    let less = Counts {
        draw_calls: 9,
        frame_allocations: 1.0,
        ..base
    };
    assert!(growth(base, less).is_empty());
    let more = Counts {
        setup_compositions: 41,
        frame_compositions: 1,
        draw_calls: 11,
        instances: 101,
        frame_allocations: 51.0,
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
