//! Runs the cloud resolution measurement of `examples/prf_cloud_quality.rs` at a small size.

#[path = "../examples/prf_cloud_quality.rs"]
mod example;

use engine_render_pipeline::clouds::CloudSettings;

#[test]
fn cloud_quality_rejects_excessive_frame_counts_before_gpu_setup() {
    for count in ["1", "4096"] {
        let options = example::Options::parse(&["--frames", count]).unwrap();
        assert_eq!(options.frames.to_string(), count);
    }
    for count in ["0", "4097", "4294967295"] {
        assert!(
            example::Options::parse(&["--frames", count]).is_err(),
            "accepted --frames {count}"
        );
    }
}

#[test]
#[ignore = "needs a graphics card"]
fn cloud_quality_command_reports_pass_time_and_difference_for_every_downscale() {
    let rows = example::run(&["--width", "320", "--height", "180", "--frames", "4"]).unwrap();
    for scene in ["sky", "pillars"] {
        for moving in [false, true] {
            let of_path: Vec<_> = rows
                .iter()
                .filter(|row| row.scene == scene && row.moving == moving)
                .collect();
            let downscales: Vec<u32> = of_path.iter().map(|row| row.downscale).collect();
            assert_eq!(downscales, [1, 2, 4], "{scene} {moving}");
            for row in of_path {
                // The suite runs on a graphics card, which has timestamp queries.
                let time = row.pass_ms.expect("a pass time");
                assert!(time > 0.0 && time.is_finite(), "{row:?}");
                assert!(row.mean_difference.is_finite(), "{row:?}");
                assert!(row.max_difference >= row.mean_difference, "{row:?}");
                if row.downscale == 1 {
                    assert_eq!(row.max_difference, 0.0, "{row:?}");
                } else {
                    assert!(row.max_difference > 0.0, "{row:?}");
                }
            }
        }
    }
    assert_eq!(CloudSettings::default().downscale, 1);
}
