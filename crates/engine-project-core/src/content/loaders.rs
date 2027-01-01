use super::*;

/// A mesh vertex.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Vertex {
    /// Position.
    pub position: [f32; 3],
    /// Texture coordinate.
    pub uv: [f32; 2],
    /// RGBA color.
    pub color: [f32; 4],
}
/// An indexed triangle mesh.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Mesh {
    /// Empty selects flat geometric normals; otherwise one normal per vertex.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub normals: Vec<[f32; 3]>,
    /// Empty means no second UV set; otherwise one finite pair per vertex
    /// (glTF `TEXCOORD_1`, v down). Only lightmap bindings read it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uv2: Vec<[f32; 2]>,
    /// The vertices.
    pub vertices: Vec<Vertex>,
    /// Indices into `vertices`, three per triangle.
    pub indices: Vec<u32>,
}
/// A decoded texture.
#[derive(Clone, Debug, PartialEq)]
pub struct Texture {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// RGBA8 pixels, rows from the top.
    pub pixels: Vec<u8>,
}
/// Loads a mesh from a JSON mesh or a `CGMESH 1` text file of at most 64 MiB.
///
/// # Errors
///
/// `asset.mesh.invalid` when the data breaks the format or its limits;
/// `project.document.malformed` for bad JSON; `project.file.too_large` or `project.file.io`
/// when the file cannot be read.
pub fn load_mesh(path: &Path) -> Result<Mesh> {
    engine_core::EngineApp::timed_load(
        "mesh",
        path,
        || read_bounded(path, 64 * 1024 * 1024),
        |bytes| decode_mesh(&bytes),
    )
}

/// Decode a bounded mesh snapshot so cache keys describe the exact parsed bytes.
///
/// # Errors
///
/// Returns the format and size errors of [`load_mesh`].
#[doc(hidden)]
pub fn decode_mesh(bytes: &[u8]) -> Result<Mesh> {
    if bytes.len() > 64 * 1024 * 1024 {
        return Err(Error::new("project.file.too_large", "Mesh exceeds 64 MiB"));
    }
    if bytes.iter().copied().find(|b| !b.is_ascii_whitespace()) == Some(b'{') {
        let mesh: Mesh = serde_json::from_slice(bytes)?;
        if (!mesh.normals.is_empty() && mesh.normals.len() != mesh.vertices.len())
            || (!mesh.uv2.is_empty() && mesh.uv2.len() != mesh.vertices.len())
            || mesh.normals.iter().flatten().any(|n| !n.is_finite())
            || mesh.uv2.iter().flatten().any(|n| !n.is_finite())
            || mesh.vertices.is_empty()
            || mesh.vertices.len() > 1_000_000
            || mesh.indices.is_empty()
            || mesh.indices.len() > 3_000_000
            || !mesh.indices.len().is_multiple_of(3)
            || mesh
                .indices
                .iter()
                .any(|&i| i as usize >= mesh.vertices.len())
            || mesh.vertices.iter().any(|v| {
                v.position
                    .iter()
                    .chain(&v.uv)
                    .chain(&v.color)
                    .any(|n| !n.is_finite())
            })
        {
            return Err(Error::new(
                "asset.mesh.invalid",
                "JSON mesh requires bounded finite vertices and valid triangle indices",
            ));
        }
        return Ok(mesh);
    }
    let source =
        std::str::from_utf8(bytes).map_err(|e| Error::new("asset.mesh.invalid", e.to_string()))?;
    let mut tokens = source
        .lines()
        .map(|line| line.split('#').next().unwrap_or(""))
        .flat_map(str::split_whitespace);
    if tokens.next() != Some("CGMESH") || tokens.next() != Some("1") {
        return Err(Error::new("asset.mesh.invalid", "Expected CGMESH 1"));
    }
    let mut mesh = Mesh::default();
    while let Some(token) = tokens.next() {
        if token != "vertex" || mesh.vertices.len() >= 1_000_000 {
            return Err(Error::new(
                "asset.mesh.invalid",
                "Expected bounded vertex list",
            ));
        }
        let mut n = [0.0_f32; 5];
        for v in &mut n {
            *v = tokens
                .next()
                .and_then(|v| v.parse().ok())
                .filter(|v: &f32| v.is_finite())
                .ok_or_else(|| {
                    Error::new("asset.mesh.invalid", "Vertex requires five finite numbers")
                })?;
        }
        mesh.vertices.push(Vertex {
            position: [n[0], n[1], n[2]],
            uv: [n[3], n[4]],
            color: [1.0; 4],
        });
    }
    if mesh.vertices.is_empty() || !mesh.vertices.len().is_multiple_of(3) {
        return Err(Error::new(
            "asset.mesh.invalid",
            "Mesh requires nonempty triangle list",
        ));
    }
    mesh.indices = (0..mesh.vertices.len() as u32).collect();
    Ok(mesh)
}
/// Loads a PNG or PPM P3 texture of at most 128 MiB and 8192 pixels per side.
///
/// # Errors
///
/// `asset.texture.invalid` when the data is not a valid image within the limits;
/// `project.file.too_large` or `project.file.io` when the file cannot be read.
pub fn load_texture(path: &Path) -> Result<Texture> {
    load_texture_with(path, |texture, _| texture)
}

/// Both the pixels and any caller-specific metadata use the same bounded read.
pub(super) fn load_texture_with<T>(
    path: &Path,
    finish: impl FnOnce(Texture, &[u8]) -> T,
) -> Result<T> {
    engine_core::EngineApp::timed_load(
        "texture",
        path,
        || read_bounded(path, 128 * 1024 * 1024),
        |bytes| Ok(finish(decode_texture(&bytes)?, &bytes)),
    )
}

pub(super) fn decode_texture(bytes: &[u8]) -> Result<Texture> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        let mut reader =
            image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Png);
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        limits.max_alloc = Some(256 * 1024 * 1024);
        reader.limits(limits);
        let image = reader
            .decode()
            .map_err(|e| Error::new("asset.texture.invalid", e.to_string()))?
            .into_rgba8();
        return Ok(Texture {
            width: image.width(),
            height: image.height(),
            pixels: image.into_raw(),
        });
    }
    let source = std::str::from_utf8(bytes)
        .map_err(|_| Error::new("asset.texture.invalid", "Expected PNG or PPM P3"))?;
    let mut tokens = source
        .lines()
        .map(|line| line.split('#').next().unwrap_or(""))
        .flat_map(str::split_whitespace);
    if tokens.next() != Some("P3") {
        return Err(Error::new(
            "asset.texture.invalid",
            "Expected PNG or PPM P3",
        ));
    }
    let mut number = || {
        tokens
            .next()
            .and_then(|s| s.parse::<u32>().ok())
            .ok_or_else(|| Error::new("asset.texture.invalid", "Expected PPM integer"))
    };
    let width = number()?;
    let height = number()?;
    let maximum = number()?;
    if width == 0 || height == 0 || width > 8192 || height > 8192 || maximum != 255 {
        return Err(Error::new(
            "asset.texture.invalid",
            "PPM requires bounded nonempty extent and max value 255",
        ));
    }
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    for _ in 0..width * height {
        for _ in 0..3 {
            let v = number()?;
            if v > 255 {
                return Err(Error::new(
                    "asset.texture.invalid",
                    "PPM channel exceeds 255",
                ));
            }
            pixels.push(v as u8);
        }
        pixels.push(255);
    }
    if tokens.next().is_some() {
        return Err(Error::new("asset.texture.invalid", "Trailing PPM data"));
    }
    Ok(Texture {
        width,
        height,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::EngineApp;

    #[test]
    fn animation_string_table_navmesh_tile_terrain_and_foliage_loads_record_their_time() {
        let directory = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(directory.path()).unwrap();
        let write = |name: &str, bytes: &[u8]| std::fs::write(root.join(name), bytes).unwrap();
        write(
            "scene.json",
            br#"{"schema":1,"scene_id":"scene","entities":[]}"#,
        );
        write(
            "project.json",
            br#"{"schema":1,"name":"timing","startup_scene":"scene.json","assets":[]}"#,
        );
        // The assets are declared after the load, so that only the calls below load them.
        let mut project = crate::Project::load(root.join("project.json")).unwrap();
        let files = [
            ("animation", "clip.json"),
            ("string_table", "table.ftl"),
            ("navigation", "nav.json"),
            ("tileset", "tiles.json"),
            ("tilemap", "map.json"),
            ("terrain", "land.terrain"),
            ("foliage", "plants.foliage"),
        ];
        for (kind, name) in files.into_iter().chain([("texture", "atlas.png")]) {
            project.assets.insert(
                kind.into(),
                crate::Asset {
                    id: kind.into(),
                    path: name.into(),
                    kind: kind.into(),
                },
            );
        }
        write(
            "clip.json",
            br#"{"version":1,"duration":1,"joints":1,"tracks":[]}"#,
        );
        write("table.ftl", b"greeting = Hello\n");
        write(
            "nav.json",
            br#"{"version":1,"input":{"vertices":[[0,0,0],[4,0,0],[0,0,4]],"triangles":[[0,1,2]]}}"#,
        );
        image::RgbaImage::new(16, 16)
            .save(root.join("atlas.png"))
            .unwrap();
        let mut tiles = engine_tilemap::TilesetDocument::new("test", "texture", [16, 16]);
        tiles.tiles = vec![engine_tilemap::TileDef {
            id: 1,
            name: "tile".into(),
            source: [0, 0, 16, 16],
            collision: engine_tilemap::CollisionKind::None,
            properties: Default::default(),
        }];
        let tiles = engine_tilemap::Tileset::from_document(tiles).unwrap();
        write("tiles.json", tiles.to_json().as_bytes());
        let map =
            engine_tilemap::Tilemap::new(engine_tilemap::CellRect::new([0, 0], [4, 4])).unwrap();
        write("map.json", map.to_json().as_bytes());
        let land =
            engine_terrain::Heightfield::from_heights(17, 17, 1.0, vec![0.0; 17 * 17]).unwrap();
        write("land.terrain", &engine_terrain::asset::encode(&land));
        let field = engine_foliage::FoliageField::new(16.0).unwrap();
        write(
            "plants.foliage",
            &engine_foliage::asset::encode(&[], &field).unwrap(),
        );

        EngineApp::set_load_timing(true);
        crate::simulation::clip::load_clip(&project, "animation").unwrap();
        crate::localization::document::load_string_table(&root.join("table.ftl")).unwrap();
        crate::simulation::navmesh::load_navmesh(&project, "navigation").unwrap();
        let (tileset, _) =
            crate::world::tilemap::assets::load_tileset(&project, "tileset").unwrap();
        crate::world::tilemap::assets::load_tilemap(&project, "tilemap", &tileset).unwrap();
        crate::world::terrain::assets::load_terrain(&project, "terrain").unwrap();
        crate::world::foliage::assets::load_foliage(&project, "foliage").unwrap();

        let records = EngineApp::load_timings();
        for (kind, name) in files {
            let path = root.join(name);
            let found: Vec<_> = records.iter().filter(|r| r.path == path).collect();
            assert_eq!(found.len(), 1, "{name}");
            assert_eq!((found[0].kind, found[0].succeeded), (kind, true));
            assert!(found[0].read_ns > 0 && found[0].decode_ns > 0, "{name}");
        }
    }

    #[test]
    fn mesh_texture_and_font_loads_record_read_and_decode_time_per_asset() {
        EngineApp::set_load_timing(true);
        let directory = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| -> std::path::PathBuf {
            let path = directory.path().join(name);
            std::fs::write(&path, text).unwrap();
            path
        };
        let mesh = write(
            "a.mesh",
            "CGMESH 1 vertex 0 0 0 0 0 vertex 1 0 0 1 0 vertex 0 1 0 0 1",
        );
        let pixels = "1 2 3 ".repeat(64 * 64);
        let texture = write("a.ppm", &format!("P3 64 64 255 {pixels}"));
        let font = write(
            "a.font.json",
            r#"{"schema":1,"texture":"t","lineHeight":5,"fallback":97,
                "glyphs":[{"codepoint":97,"source":[0,0,1,1],"advance":1,"bearing":[0,0]}]}"#,
        );
        let face = write("a.ttf", "not a font");
        let invalid_atlas = write(
            "missing-glyph.font.json",
            r#"{"schema":1,"texture":"t","lineHeight":5,"fallback":63,
                "glyphs":[{"codepoint":97,"source":[0,0,1,1],"advance":1,"bearing":[0,0]}]}"#,
        );
        load_mesh(&mesh).unwrap();
        load_texture(&texture).unwrap();
        super::super::load_font(&font).unwrap();
        let error = super::super::load_font(&invalid_atlas).unwrap_err();
        assert_eq!(error.diagnostics[0].code, "asset.font.invalid");
        assert_eq!(
            error.diagnostics[0].message,
            "Font fallback glyph is missing"
        );
        assert!(super::super::load_font_face(&face).is_err());

        let records = EngineApp::load_timings();
        for (kind, path, succeeded) in [
            ("mesh", mesh, true),
            ("texture", texture, true),
            ("font", font, true),
            ("font", invalid_atlas, false),
            ("font", face, false),
        ] {
            let found: Vec<_> = records.iter().filter(|r| r.path == path).collect();
            assert_eq!(found.len(), 1, "{}", path.display());
            assert_eq!((found[0].kind, found[0].succeeded), (kind, succeeded));
            assert!(found[0].read_ns > 0 && found[0].decode_ns > 0);
        }
    }
}
