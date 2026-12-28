//! Texture memory, upload bytes and image error of the block-compressed
//! textures of one scene's project, against their RGBA8 form.
//!
//! `cargo run --release --locked -p engine-desktop --example prf_block_textures -- <project.json>`
//!
//! Compresses in memory as packaging does; nothing is written. Image error is of
//! the base level over the channels the format keeps, in 8-bit steps.

use engine_project::Project;
use engine_project::content::graphics::measure;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let manifest = std::env::args()
        .nth(1)
        .ok_or("usage: prf_block_textures <project.json>")?;
    let project = Project::load(manifest)?;
    let mut totals = [0_u64; 4];
    for asset in project.assets.values().filter(|a| a.kind == "texture") {
        let Some(report) = measure(&project, &asset.id)? else {
            println!(
                "{}: stays RGBA8 (a side is not a multiple of four)",
                asset.id
            );
            continue;
        };
        let values = [
            report.rgba8_memory,
            report.block_memory,
            report.rgba8_upload,
            report.block_upload,
        ];
        println!(
            "{}: {:?}, memory {} -> {} B, upload {} -> {} B, RMSE {:.3}, max error {}",
            asset.id,
            report.format,
            values[0],
            values[1],
            values[2],
            values[3],
            report.rmse,
            report.max_error
        );
        for (total, value) in totals.iter_mut().zip(values) {
            *total += value;
        }
    }
    println!(
        "total: memory {} -> {} B, upload {} -> {} B",
        totals[0], totals[1], totals[2], totals[3]
    );
    Ok(())
}
