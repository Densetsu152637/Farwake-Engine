use super::*;
use crate::content::{load_mesh, load_texture};
use std::fs;
use std::sync::Arc;

const TRIANGLE: &str = "CGMESH 1\nvertex 0 0 0 0 0\nvertex 1 0 0 1 0\nvertex 0 1 0 0 1";

fn fixture() -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("scene.json"),
        r#"{"schema":1,"scene_id":"scene","entities":[]}"#,
    )
    .unwrap();
    fs::write(
        root.join("project.json"),
        r#"{"schema":1,"name":"pack","startup_scene":"scene.json","assets":[
            {"id":"albedo","path":"a.png","kind":"texture"},
            {"id":"near","path":"near.json","kind":"mesh"}
        ]}"#,
    )
    .unwrap();
    let mut mesh = crate::content::loaders::decode_mesh(TRIANGLE.as_bytes()).unwrap();
    mesh.normals = vec![[0., 0., 1.]; 3];
    mesh.uv2 = vec![[0.25, 0.75]; 3];
    mesh.indices = [2, 1, 0].repeat(6000);
    fs::write(root.join("near.json"), serde_json::to_vec(&mesh).unwrap()).unwrap();
    image::RgbaImage::from_fn(257, 131, |x, y| image::Rgba([x as u8, y as u8, 13, 45]))
        .save(root.join("a.png"))
        .unwrap();
    let project = Project::load(root.join("project.json")).unwrap();
    (dir, project)
}

#[test]
fn every_mip_matches_center_sampling_and_upload_pitch_in_reverse_order() {
    let (_dir, project) = fixture();
    let original = load_texture(&project.resolve_asset("albedo").unwrap()).unwrap();
    cook(&project, "albedo").unwrap();
    let mut pack = Pack::open(&project, "albedo").unwrap();
    let mut staging = vec![0; WINDOW];
    let mut rows = [0; 9];
    for i in (0..pack.chunks().len()).rev() {
        let chunk = pack.chunks()[i];
        let Stream::Mip { level, size, pitch } = chunk.stream else {
            panic!()
        };
        assert_eq!(pitch, (size[0] * 4).next_multiple_of(256));
        let data = pack.read(i, &mut staging).unwrap();
        for (j, row) in data.chunks(pitch as usize).enumerate() {
            let y = chunk.offset / pitch + j as u32;
            let sy = (2 * y + 1) * original.height / (2 * size[1]);
            for x in 0..size[0] {
                let sx = (2 * x + 1) * original.width / (2 * size[0]);
                let start = ((sy * original.width + sx) * 4) as usize;
                let dst = x as usize * 4;
                assert_eq!(&row[dst..dst + 4], &original.pixels[start..start + 4]);
            }
            assert!(row[size[0] as usize * 4..].iter().all(|&b| b == 0));
            rows[level as usize] += 1;
        }
    }
    assert_eq!(rows, [131, 65, 32, 16, 8, 4, 2, 1, 1]);
}

#[test]
fn local_and_mounted_lods_match_the_original_vertex_and_index_streams() {
    let (dir, project) = fixture();
    let root = dir.path().join("lod");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("far.mesh"), TRIANGLE).unwrap();
    fs::write(
        root.join("content.json"),
        r#"{"schema":1,"assets":[{"id":"far","kind":"mesh","path":"far.mesh"}]}"#,
    )
    .unwrap();
    project
        .content_roots
        .register("lod", &root, dir.path())
        .unwrap();
    for id in ["near", "@lod/far"] {
        let mesh = load_mesh(&project.resolve_asset(id).unwrap()).unwrap();
        cook(&project, id).unwrap();
        let mut pack = Pack::open(&project, id).unwrap();
        let mut staging = vec![0; WINDOW];
        let mut bytes = Vec::new();
        for i in 0..pack.chunks().len() {
            bytes.extend_from_slice(pack.read(i, &mut staging).unwrap());
        }
        let mut expected = Vec::new();
        for (i, v) in mesh.vertices.iter().enumerate() {
            let normal = mesh.normals.get(i).copied().unwrap_or_default();
            expected.extend(v.position);
            expected.extend(v.uv);
            expected.extend(v.color);
            expected.extend(normal);
        }
        expected.extend(mesh.uv2.into_iter().flatten());
        let mut reference: Vec<_> = expected.into_iter().flat_map(f32::to_le_bytes).collect();
        reference.extend(mesh.indices.into_iter().flat_map(u32::to_le_bytes));
        assert_eq!(bytes, reference);
    }
    project.content_roots.unregister("lod");
    assert!(Pack::open(&project, "@lod/far").is_err());
}

#[test]
fn stale_missing_truncated_and_corrupt_packs_never_deliver_bad_ranges() {
    let (_dir, project) = fixture();
    let id = "near";
    let path = project.root.join(filename(id));
    assert!(Pack::open(&project, id).is_err());
    cook(&project, id).unwrap();
    assert!(cook(&project, id).is_err());
    assert!(Pack::open_known(&project, id, [0; 32]).is_err());
    let mut data = fs::read(&path).unwrap();
    data[32] ^= 1;
    fs::write(&path, &data).unwrap();
    assert!(Pack::open(&project, id).is_err());
    data[32] ^= 1;
    data[HEADER] ^= 1;
    fs::write(&path, &data).unwrap();
    let mut pack = Pack::open(&project, id).unwrap();
    let mut staging = vec![0; WINDOW];
    assert!(pack.read(usize::MAX, &mut staging).is_err());
    assert!(pack.read(1, &mut []).is_err());
    assert!(pack.read(0, &mut staging).is_err());
    assert!(pack.read(1, &mut staging).is_ok());
    drop(pack);
    data[HEADER] ^= 1;
    let last = data.len() - 1;
    data[last] ^= 1;
    fs::write(&path, &data).unwrap();
    assert!(Pack::open(&project, id).is_err());
    data[last] ^= 1;
    fs::write(&path, &data[..last]).unwrap();
    assert!(Pack::open(&project, id).is_err());
    fs::write(&path, &data).unwrap();
    fs::write(project.resolve_asset(id).unwrap(), TRIANGLE).unwrap();
    assert!(Pack::open(&project, id).is_err());
    assert!(load_mesh(&project.resolve_asset(id).unwrap()).is_ok());
}

// A colour ramp, a smooth tangent-space normal map and a ramp used both ways.
fn block_fixture() -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("scene.json"),
        r#"{"schema":1,"scene_id":"scene","entities":[]}"#,
    )
    .unwrap();
    fs::write(
        root.join("materials.json"),
        r#"[{"texture":"colour","normal_texture":"normal"},
            {"texture":"shared","normal_texture":"shared"}]"#,
    )
    .unwrap();
    fs::write(
        root.join("project.json"),
        r#"{"schema":1,"name":"blocks","startup_scene":"scene.json","assets":[
            {"id":"colour","path":"colour.png","kind":"texture"},
            {"id":"normal","path":"normal.png","kind":"texture"},
            {"id":"shared","path":"shared.png","kind":"texture"}
        ]}"#,
    )
    .unwrap();
    image::RgbaImage::from_fn(64, 64, |x, y| {
        image::Rgba([((x + y) * 2) as u8, (x + y) as u8, 200, 255])
    })
    .save(root.join("colour.png"))
    .unwrap();
    fs::copy(root.join("colour.png"), root.join("shared.png")).unwrap();
    image::RgbaImage::from_fn(64, 64, |x, y| {
        let n = [(x as f32 * 0.2).sin() * 0.3, (y as f32 * 0.2).cos() * 0.3];
        let z = (1.0 - n[0] * n[0] - n[1] * n[1]).sqrt();
        let byte = |v: f32| (v * 127.5 + 127.5).round() as u8;
        image::Rgba([byte(n[0]), byte(n[1]), byte(z), 255])
    })
    .save(root.join("normal.png"))
    .unwrap();
    let project = Project::load(root.join("project.json")).unwrap();
    (dir, project)
}

#[test]
fn cooked_block_textures_report_memory_upload_bytes_and_bounded_image_error() {
    const RMSE_BOUND: f64 = 2.0;
    let (_dir, project) = block_fixture();
    for (id, format) in [("colour", BlockFormat::Bc7), ("normal", BlockFormat::Bc5)] {
        let report = measure(&project, id).unwrap().unwrap();
        println!("{id}: {report:?}");
        assert_eq!(report.format, format);
        assert_eq!([report.rgba8_memory, report.block_memory], [21_844, 5_488]);
        assert_eq!([report.rgba8_upload, report.block_upload], [32_512, 8_448]);
        assert!(report.rmse <= RMSE_BOUND, "{id}: {report:?}");

        // The cooked pack holds the same blocks: decode them against the source.
        cook(&project, id).unwrap();
        let source = Arc::new(load_texture(&project.resolve_asset(id).unwrap()).unwrap());
        let _attachment = attach(&project, id, &source).unwrap();
        let blocks = cooked(&source).unwrap();
        assert_eq!((blocks.format, blocks.size), (format, [64, 64]));
        assert_eq!(blocks.levels.len(), 7);
        let decoded = super::block::decode_base(format, &source, &blocks.levels[0]);
        let channels = format.channels();
        let squares: u64 = source
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .zip(decoded.as_chunks::<4>().0)
            .flat_map(|(a, b)| (0..channels).map(move |c| u64::from(a[c].abs_diff(b[c])).pow(2)))
            .sum();
        let rmse = (squares as f64 / (64 * 64 * channels) as f64).sqrt();
        assert_eq!(rmse, report.rmse, "{id}");
    }
}

#[test]
fn batch_measurement_separates_padded_ranges_from_tight_eager_payloads() {
    let (_dir, project) = block_fixture();
    // Repurpose the shared fixture's third texture as an RGBA8-only image.
    image::RgbaImage::new(7, 5)
        .save(project.resolve_asset("shared").unwrap())
        .unwrap();
    let rows = measure_all(&project).unwrap();
    assert_eq!(rows.len(), 3);
    let odd = rows.iter().find(|row| row.id == "shared").unwrap();
    assert!(odd.blocks.is_none());
    assert_eq!(
        [odd.rgba8_base, odd.rgba8_mips, odd.rgba8_pack],
        [140, 168, 2048]
    );
    assert_eq!(odd.eager_bytes(false, false), 140);
    assert_eq!(odd.eager_bytes(true, true), 140);
    assert_eq!(rows.iter().map(|row| row.rgba8_pack).sum::<u64>(), 67_072);
    assert_eq!(
        rows.iter()
            .filter_map(|row| row.blocks)
            .map(|b| b.block_upload)
            .sum::<u64>(),
        16_896
    );
    let total = |bc, lit| rows.iter().map(|row| row.eager_bytes(bc, lit)).sum::<u64>();
    assert_eq!(total(false, true), 32_908);
    assert_eq!(total(true, false), 22_012);
    assert_eq!(total(true, true), 11_116);

    cook_all(&project).unwrap();
    for row in rows {
        let (texture, _guard) = load_for_render(&project, &row.id).unwrap();
        assert_eq!(row.rgba8_base, texture.pixels.len() as u64);
        let queued = cooked(&texture).map_or(row.rgba8_base, |mips| {
            mips.levels.iter().map(|level| level.len() as u64).sum()
        });
        assert_eq!(row.eager_bytes(true, true), queued);
        let packed = Pack::open(&project, &row.id).unwrap();
        let actual: u64 = packed
            .chunks()
            .iter()
            .map(|chunk| u64::from(chunk.bytes))
            .sum();
        assert_eq!(
            actual,
            row.rgba8_pack + row.blocks.map_or(0, |b| b.block_upload)
        );
    }
}

#[test]
fn packaging_cooks_bc5_only_for_textures_used_solely_as_normal_maps() {
    let (_dir, project) = block_fixture();
    cook_all(&project).unwrap();
    let layout = |id| Pack::open(&project, id).unwrap().layout();
    let size = |layout| match layout {
        Layout::Bc7 { width, height } => (BlockFormat::Bc7, width, height),
        Layout::Bc5 { width, height } => (BlockFormat::Bc5, width, height),
        other => panic!("{other:?}"),
    };
    assert_eq!(size(layout("colour")), (BlockFormat::Bc7, 64, 64));
    assert_eq!(size(layout("normal")), (BlockFormat::Bc5, 64, 64));
    assert_eq!(size(layout("shared")), (BlockFormat::Bc7, 64, 64));
    // The RGBA8 chain stays in front of the blocks as the fallback.
    let pack = Pack::open(&project, "colour").unwrap();
    let first_block = pack
        .chunks()
        .iter()
        .position(|c| matches!(c.stream, Stream::Block { .. }))
        .unwrap();
    assert!(
        pack.chunks()[..first_block]
            .iter()
            .any(|c| matches!(c.stream, Stream::Mip { level: 6, .. }))
    );
}

#[test]
fn render_load_checks_a_single_decode_and_propagates_source_errors() {
    let (_dir, mut project) = block_fixture();
    // Project validation may already have timed the original file while a
    // different test enabled the process-wide recorder. Use a fresh path.
    fs::rename(
        project.resolve_asset("colour").unwrap(),
        project.root.join("fresh.png"),
    )
    .unwrap();
    project.assets.get_mut("colour").unwrap().path = "fresh.png".into();
    let path = project.resolve_asset("colour").unwrap();
    cook(&project, "colour").unwrap();
    engine_core::EngineApp::set_load_timing(true);
    let (texture, attachment) = load_for_render(&project, "colour").unwrap();
    let guard = attachment.unwrap();
    let records = engine_core::EngineApp::load_timings();
    assert_eq!(records.iter().filter(|entry| entry.path == path).count(), 1);
    let blocks = Arc::downgrade(&cooked(&texture).unwrap());
    drop(guard);
    assert!(blocks.upgrade().is_none());
    assert!(cooked(&texture).is_none());
    fs::write(path, "invalid image").unwrap();
    assert!(load_for_render(&project, "colour").is_err());
}

#[test]
fn replacing_a_valid_pack_with_a_different_size_or_rgba_only_asset_retires_the_guard() {
    for size in [[32, 16], [7, 5]] {
        let (_dir, project) = block_fixture();
        let path = project.resolve_asset("colour").unwrap();
        cook(&project, "colour").unwrap();
        let (old, guard) = load_for_render(&project, "colour").unwrap();
        let _old_guard = guard.unwrap();
        assert!(cooked(&old).is_some());
        fs::remove_file(project.root.join(filename("colour"))).unwrap();
        image::RgbaImage::new(size[0], size[1]).save(path).unwrap();
        cook(&project, "colour").unwrap();
        assert!(attach(&project, "colour", &old).is_none());
        assert!(cooked(&old).is_none());
        let (new, fresh_guard) = load_for_render(&project, "colour").unwrap();
        assert_eq!([new.width, new.height], size);
        assert_eq!(cooked(&new).is_some(), size == [32, 16]);
        assert_eq!(fresh_guard.is_some(), size == [32, 16]);
    }
}

#[test]
fn same_size_replacement_cannot_attach_to_previous_pixels() {
    let (_dir, project) = block_fixture();
    let path = project.resolve_asset("colour").unwrap();
    let old = Arc::new(load_texture(&path).unwrap());
    image::RgbaImage::new(64, 64).save(&path).unwrap();
    cook(&project, "colour").unwrap();
    assert!(attach(&project, "colour", &old).is_none());
    assert!(cooked(&old).is_none());
    let new = Arc::new(load_texture(&path).unwrap());
    let _new_attachment = attach(&project, "colour", &new).unwrap();
    assert_eq!(cooked(&new).unwrap().format, BlockFormat::Bc7);
}

#[test]
fn failed_refresh_retires_the_previous_mips_on_the_same_texture() {
    for failure in ["missing", "stale", "corrupt"] {
        let (_dir, project) = block_fixture();
        let path = project.resolve_asset("colour").unwrap();
        let source = Arc::new(load_texture(&path).unwrap());
        cook(&project, "colour").unwrap();
        let _attachment = attach(&project, "colour", &source).unwrap();
        assert!(cooked(&source).is_some());
        let pack = project.root.join(filename("colour"));
        match failure {
            "missing" => fs::remove_file(pack).unwrap(),
            "stale" => {
                // Same pixels, a different encoded source digest.
                let pixels = source
                    .pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|[r, g, b, _]| format!("{r} {g} {b} "))
                    .collect::<String>();
                fs::write(&path, format!("P3 64 64 255 {pixels}")).unwrap();
                assert_eq!(load_texture(&path).unwrap(), *source);
            }
            _ => {
                let mut bytes = fs::read(&pack).unwrap();
                let chunk = Pack::open(&project, "colour")
                    .unwrap()
                    .chunks()
                    .last()
                    .copied()
                    .unwrap();
                bytes[chunk.file_offset as usize] ^= 1;
                fs::write(pack, bytes).unwrap();
            }
        }
        assert!(attach(&project, "colour", &source).is_none(), "{failure}");
        assert!(
            cooked(&source).is_none(),
            "{failure} left old blocks attached"
        );
    }
}

#[test]
fn colour_use_in_a_declared_scene_with_a_non_json_suffix_rules_out_bc5() {
    let (_dir, project) = block_fixture();
    fs::write(
        project.root.join("level.scene"),
        r#"{"schema":1,"scene_id":"level","entities":[{"id":"plane","name":"Plane",
            "components":{"Transform":{"position":[0,0,0]},"SpriteRenderer":{"texture":"normal"}}}]}"#,
    )
    .unwrap();
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(&project.manifest).unwrap()).unwrap();
    manifest["assets"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "id": "level", "path": "level.scene", "kind": "scene"
        }));
    fs::write(&project.manifest, manifest.to_string()).unwrap();
    let project = Project::load(&project.manifest).unwrap();
    assert_eq!(
        measure(&project, "normal").unwrap().unwrap().format,
        BlockFormat::Bc7
    );
    cook_all(&project).unwrap();
    assert!(matches!(
        Pack::open(&project, "normal").unwrap().layout(),
        Layout::Bc7 { .. }
    ));
}

#[test]
fn only_direct_normal_values_and_real_manifest_declarations_qualify_for_bc5() {
    let (_dir, project) = block_fixture();
    for other in [
        r#"{"kind":"metadata","path":"preview","id":"normal"}"#,
        r#"{"normal_texture":["normal"]}"#,
        r#"{"texture":"normal""#,
    ] {
        fs::write(project.root.join("other.json"), other).unwrap();
        assert_eq!(
            measure(&project, "normal").unwrap().unwrap().format,
            BlockFormat::Bc7,
            "{other}"
        );
    }
}

#[test]
fn textures_without_a_usable_pack_keep_their_rgba8_pixels() {
    let (_dir, project) = block_fixture();
    let path = project.resolve_asset("colour").unwrap();
    let (source, missing) = load_for_render(&project, "colour").unwrap();
    assert!(missing.is_none());
    assert_eq!(*source, load_texture(&path).unwrap());
    assert!(attach(&project, "colour", &source).is_none(), "no pack");

    cook(&project, "colour").unwrap();
    let guard = attach(&project, "colour", &source).expect("matching pack");
    assert_eq!(cooked(&source).unwrap().format, BlockFormat::Bc7);

    // Keep the dimensions unchanged so freshness must depend on the contents.
    let changed = image::RgbaImage::from_pixel(64, 64, image::Rgba([23, 91, 184, 255]));
    changed.save(&path).unwrap();
    let (replacement, stale) = load_for_render(&project, "colour").unwrap();
    assert!(stale.is_none());
    assert_eq!(replacement.pixels, *changed.as_raw());
    assert_ne!(replacement.pixels, source.pixels);
    assert!(
        attach(&project, "colour", &replacement).is_none(),
        "stale pack"
    );
    assert!(cooked(&replacement).is_none());
    drop(guard);
    assert!(cooked(&source).is_none());
}
