//! Exercise the pipeline workers of each feature, separate from the workers
//! that prepare the features themselves.

use engine_render_pipeline::{
    BoxResult, Error, FeatureContext, FeatureDescriptor, FeatureRegistry, FeatureSetup, GpuContext,
    PipelineFeature, ScenePipeline, Stage,
};
use std::{collections::HashSet, sync::Mutex, thread};

const MISSING_ENTRY: &str = "missing_pipeline_entry";

struct PipelineProbe {
    name: &'static str,
    middle_entry: &'static str,
}

impl PipelineFeature for PipelineProbe {
    fn descriptor(&self) -> FeatureDescriptor {
        FeatureDescriptor::new(self.name, Stage::Prepare)
    }

    fn prepare(&mut self, setup: &FeatureSetup<'_>) -> BoxResult<()> {
        // The module is always valid. Only the middle pipeline can be rejected.
        let module = setup
            .gpu
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(self.name),
                source: wgpu::ShaderSource::Wgsl("@compute @workgroup_size(1) fn main() {}".into()),
            });
        let workers = Mutex::new(HashSet::new());
        let [first, middle, last] = setup.create_concurrently(
            [(0, "main"), (1, self.middle_entry), (2, "main")],
            |device, (slot, entry)| {
                workers.lock().unwrap().insert(thread::current().id());
                let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(self.name),
                    layout: None,
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    cache: None,
                });
                (slot, pipeline)
            },
        );
        let workers = workers.into_inner().unwrap();
        assert_eq!(workers.len(), 3, "{} used {workers:?}", self.name);
        assert!(!workers.contains(&thread::current().id()));
        // Propagating a misplaced error here would still name the right feature.
        assert_eq!(first.expect("the first pipeline is valid").0, 0);
        assert_eq!(last.expect("the last pipeline is valid").0, 2);
        if self.middle_entry == MISSING_ENTRY {
            let error = middle.expect_err("a missing entry point must reject its own pipeline");
            assert!(
                matches!(&error, Error::Validation(message) if message.contains(MISSING_ENTRY)),
                "{error:#}"
            );
            return Err(error.into());
        }
        assert_eq!(middle?.0, 1);
        Ok(())
    }

    fn encode(&mut self, _ctx: &mut FeatureContext<'_>) -> BoxResult<()> {
        Ok(())
    }
}

fn probes(first: &'static str, second: &'static str) -> BoxResult<FeatureRegistry> {
    let mut registry = FeatureRegistry::default();
    for (name, middle_entry) in [("test.first", first), ("test.second", second)] {
        registry.register(PipelineProbe { name, middle_entry })?;
    }
    Ok(registry)
}

#[test]
#[ignore = "needs a Vulkan, DX12 or Metal adapter"]
fn feature_setup_builds_on_separate_threads_and_isolates_a_rejected_pipeline() -> BoxResult<()> {
    let gpu = pollster::block_on(GpuContext::headless())?;
    let backend = gpu.adapter.get_info().backend;
    assert!(
        matches!(
            backend,
            wgpu::Backend::Vulkan | wgpu::Backend::Dx12 | wgpu::Backend::Metal
        ),
        "parallel pipeline creation requires Vulkan, DX12 or Metal, got {backend:?}"
    );
    let mut pipeline = ScenePipeline::new(gpu)?;
    for (first, second, rejected, accepted) in [
        (MISSING_ENTRY, "main", "test.first", "test.second"),
        ("main", MISSING_ENTRY, "test.second", "test.first"),
    ] {
        let error = pipeline.add_features(probes(first, second)?).unwrap_err();
        let diagnostic = format!("{error:#}");
        assert!(matches!(error, Error::Context { .. }), "{diagnostic}");
        assert_eq!(
            error.to_string(),
            format!("preparing render feature {rejected}")
        );
        assert!(diagnostic.contains(MISSING_ENTRY), "{diagnostic}");
        assert!(!diagnostic.contains(accepted), "{diagnostic}");
        let names = pipeline.registry().names();
        assert!(!names.contains(&accepted) && !names.contains(&rejected));
        pipeline.gpu().check_errors()?;
    }
    // Both names must still be available after each failed batch.
    pipeline.add_features(probes("main", "main")?)?;
    let names = pipeline.registry().names();
    assert!(names.contains(&"test.first") && names.contains(&"test.second"));
    pipeline.gpu().check_errors()?;
    Ok(())
}
