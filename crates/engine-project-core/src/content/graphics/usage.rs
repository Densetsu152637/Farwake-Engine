//! Which declared textures a project uses only as normal maps.

use crate::{Project, Result, schema::read_bounded};
use serde_json::Value;
use std::collections::HashSet;
use std::path::Path;

/// Document key of a material's tangent-space normal map.
const NORMAL_KEY: &str = "normal_texture";

/// Texture IDs that the project's JSON documents name as a `normal_texture` and
/// nowhere else, apart from their asset declaration. Only those cook to BC5,
/// which drops blue and alpha. References from scripts or native code are not
/// seen.
pub(super) fn normal_only(project: &Project) -> Result<HashSet<String>> {
    let mut normal = HashSet::new();
    let mut other = HashSet::new();
    walk(&project.root, &mut |document| {
        collect(document, "", &mut normal, &mut other);
    })?;
    normal.retain(|id| !other.contains(id));
    Ok(normal)
}

// Symbolic links are not followed, so the walk stays inside the project.
fn walk(directory: &Path, visit: &mut impl FnMut(&Value)) -> Result<()> {
    for entry in std::fs::read_dir(directory)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_dir() {
            walk(&path, visit)?;
        } else if kind.is_file()
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
            && let Ok(bytes) = read_bounded(&path, 64 * 1024 * 1024)
            && let Ok(document) = serde_json::from_slice::<Value>(&bytes)
        {
            visit(&document);
        }
    }
    Ok(())
}

fn collect(value: &Value, key: &str, normal: &mut HashSet<String>, other: &mut HashSet<String>) {
    match value {
        Value::String(text) => {
            let set = if key == NORMAL_KEY { normal } else { other };
            set.insert(text.clone());
        }
        Value::Array(items) => {
            for item in items {
                collect(item, key, normal, other);
            }
        }
        Value::Object(fields) => {
            let declaration = fields.contains_key("kind") && fields.contains_key("path");
            for (name, item) in fields {
                if !(declaration && name == "id") {
                    collect(item, name, normal, other);
                }
            }
        }
        _ => {}
    }
}
