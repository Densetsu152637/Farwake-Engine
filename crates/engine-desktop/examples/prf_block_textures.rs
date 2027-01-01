//! Compare packed, tight all-mip and eager texture payloads without writing files.
//!
//! `cargo run --release --locked -p engine-desktop --example prf_block_textures -- <project.json>`

use engine_project::Project;
use engine_project::content::graphics::measure_all;

fn print_payloads(name: &str, bytes: [u64; 7]) {
    let [
        rgba_pack,
        extra_blocks,
        rgba_mips,
        selected_mips,
        rgba,
        bc7,
        bc_lit,
    ] = bytes;
    println!("{name}  padded pack RGBA8 {rgba_pack} B + extra blocks {extra_blocks} B");
    println!("  tight all mips  RGBA8 {rgba_mips} B, blocks where available {selected_mips} B");
    println!(
        "  eager  BC off {rgba} B, full-channel bindings {bc7} B, built-in normals {bc_lit} B"
    );
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let manifest = std::env::args_os()
        .nth(1)
        .ok_or("usage: prf_block_textures <project.json>")?;
    let project = Project::load(manifest)?;
    let mut totals = [0_u64; 7];
    println!("Each eager scenario counts one upload per declared texture. The last two enable BC.");
    for row in measure_all(&project)? {
        let values = [
            row.rgba8_pack,
            row.blocks.map_or(0, |blocks| blocks.block_upload),
            row.rgba8_mips,
            row.blocks
                .map_or(row.rgba8_mips, |blocks| blocks.block_memory),
            row.eager_bytes(false, false),
            row.eager_bytes(true, false),
            row.eager_bytes(true, true),
        ];
        print_payloads(&row.id, values);
        if let Some(blocks) = row.blocks {
            println!(
                "  {:?} base, {} retained channels  RMSE {:.3}, maximum error {} (8-bit steps)",
                blocks.format,
                blocks.format.channels(),
                blocks.rmse,
                blocks.max_error
            );
        } else {
            println!("  RGBA8 only");
        }
        for (total, value) in totals.iter_mut().zip(values) {
            *total += value;
        }
    }
    print_payloads("total", totals);
    Ok(())
}
