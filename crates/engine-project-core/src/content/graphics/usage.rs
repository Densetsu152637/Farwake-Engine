//! A single conservative usage scan per cooking or measurement batch.

use crate::{
    Error, Project, Result,
    content_roots::is_link,
    schema::{confined_file, read_bounded},
};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

const MIB: u64 = 1024 * 1024;
const MAX_DEPTH: usize = 32;
const LIMITS: Budget = Budget {
    visits: 65_536,
    bytes: 128 * MIB,
    path_bytes: 16 * 1024 * 1024,
};

/// Generated entries that neither packaging nor texture classification reads.
pub fn excluded_from_package(name: &OsStr) -> bool {
    [
        ".git", "target", "build", "dist", "release", ".derived", "saves", "logs",
    ]
    .iter()
    .any(|skip| name == *skip)
}

#[derive(Clone, Copy)]
struct Budget {
    visits: usize,
    bytes: u64,
    path_bytes: usize,
}

fn incomplete() -> Error {
    Error::new(
        "asset.usage.incomplete",
        "Texture scan exceeded a limit or encountered an unusable path or document",
    )
}

impl Budget {
    fn visit(&mut self, relative: &Path) -> Result<()> {
        self.visits = self.visits.checked_sub(1).ok_or_else(incomplete)?;
        self.path_bytes = self
            .path_bytes
            .checked_sub(relative.as_os_str().len())
            .ok_or_else(incomplete)?;
        Ok(())
    }
}

#[derive(Default)]
struct Usage {
    normal: bool,
    other: bool,
}

struct Scan<'a> {
    root: &'a Path,
    remaining: Budget,
    usage: HashMap<&'a str, Usage>,
    declared_documents: HashSet<PathBuf>,
}

#[cfg(test)]
thread_local! {
    static SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(super) fn normal_only(project: &Project) -> HashSet<String> {
    classify(project, LIMITS)
}

fn classify(project: &Project, budget: Budget) -> HashSet<String> {
    #[cfg(test)]
    SCANS.set(SCANS.get() + 1);
    let mut scan = Scan::new(project, budget);
    if let Err(error) = scan.scan_project(project) {
        tracing::warn!(%error, "incomplete texture usage scan, retaining all channels");
        return HashSet::new();
    }
    scan.usage
        .into_iter()
        .filter(|(_, usage)| usage.normal && !usage.other)
        .map(|(id, _)| id.to_owned())
        .collect()
}

impl<'a> Scan<'a> {
    fn new(project: &'a Project, remaining: Budget) -> Self {
        let usage = project
            .assets
            .values()
            .filter(|asset| asset.kind == "texture")
            .map(|asset| (asset.id.as_str(), Usage::default()))
            .collect();
        Self {
            root: &project.root,
            remaining,
            usage,
            declared_documents: HashSet::new(),
        }
    }

    fn scan_project(&mut self, project: &Project) -> Result<()> {
        let manifest = project
            .manifest
            .strip_prefix(self.root)
            .map_err(|_| incomplete())?;
        self.declared(manifest, 16 * MIB, Document::Manifest)?;
        self.declared(&project.startup_scene, 16 * MIB, Document::Content)?;
        for asset in project.assets.values() {
            let (limit, role) = match asset.kind.as_str() {
                "scene" | "prefab" | "tileset" => (16 * MIB, Document::Content),
                "partition" => (16 * MIB, Document::Partition),
                "graph" => (engine_graph::MAX_DOCUMENT_BYTES as u64, Document::Content),
                "font" => (4 * MIB, Document::Content),
                _ => continue,
            };
            self.declared(&asset.path, limit, role)?;
        }
        self.walk(self.root, 0)
    }

    // Explicit documents can have any suffix. Check every component before
    // canonicalization so a junction inside the project cannot hide a use.
    fn declared(&mut self, relative: &Path, limit: u64, role: Document) -> Result<()> {
        self.remaining.visit(relative)?;
        let mut path = self.root.to_owned();
        for (depth, component) in relative.components().enumerate() {
            if component == Component::CurDir {
                continue;
            }
            let Component::Normal(name) = component else {
                return Err(incomplete());
            };
            if depth > MAX_DEPTH || excluded_from_package(name) {
                return Err(incomplete());
            }
            path.push(name);
            if is_link(&path.symlink_metadata()?) {
                return Err(incomplete());
            }
        }
        let file = confined_file(self.root, relative)?;
        let canonical = file.strip_prefix(self.root).map_err(|_| incomplete())?;
        if !self.declared_documents.insert(canonical.to_owned()) {
            return if matches!(role, Document::Partition) {
                Err(incomplete())
            } else {
                Ok(())
            };
        }
        let cells = self.read(&file, limit, role)?;
        for cell in cells {
            self.declared(&cell, 16 * MIB, Document::Content)?;
        }
        Ok(())
    }

    // Keep only the current directory chain. The traversal has no unbounded
    // pending list and the per-path budget includes explicitly referenced files.
    fn walk(&mut self, directory: &Path, depth: usize) -> Result<()> {
        if depth > MAX_DEPTH {
            return Err(incomplete());
        }
        for entry in std::fs::read_dir(directory)? {
            let entry = entry?;
            if excluded_from_package(&entry.file_name()) {
                continue;
            }
            let path = entry.path();
            self.remaining
                .visit(path.strip_prefix(self.root).map_err(|_| incomplete())?)?;
            let meta = path.symlink_metadata()?;
            if is_link(&meta) {
                return Err(incomplete());
            }
            if meta.is_dir() {
                self.walk(&path, depth + 1)?;
            } else if path
                .extension()
                .is_some_and(|suffix| suffix.eq_ignore_ascii_case("json"))
            {
                if !meta.is_file() {
                    return Err(incomplete());
                }
                let relative = path.strip_prefix(self.root).map_err(|_| incomplete())?;
                let file = confined_file(self.root, relative)?;
                let canonical = file.strip_prefix(self.root).map_err(|_| incomplete())?;
                if !self.declared_documents.contains(canonical) {
                    self.read(&file, 64 * MIB, Document::Content)?;
                }
            }
        }
        Ok(())
    }

    fn read(&mut self, path: &Path, limit: u64, role: Document) -> Result<Vec<PathBuf>> {
        let bytes = read_bounded(path, limit.min(self.remaining.bytes))?;
        self.remaining.bytes -= bytes.len() as u64;
        let mut document: Value = serde_json::from_slice(&bytes)?;
        drop(bytes);
        if matches!(role, Document::Manifest)
            && let Some(assets) = document.get_mut("assets").and_then(Value::as_array_mut)
        {
            for asset in assets {
                if let Some(fields) = asset.as_object_mut() {
                    fields.remove("id");
                }
            }
        }
        self.collect(&document, false);
        if !matches!(role, Document::Partition) {
            return Ok(Vec::new());
        }
        let cells = document
            .get("cells")
            .and_then(Value::as_array)
            .ok_or_else(incomplete)?;
        if cells.len() > self.remaining.visits {
            return Err(incomplete());
        }
        let mut available = self.remaining.path_bytes;
        cells
            .iter()
            .map(|cell| {
                let name = cell
                    .get("file")
                    .and_then(Value::as_str)
                    .ok_or_else(incomplete)?;
                available = available.checked_sub(name.len()).ok_or_else(incomplete)?;
                Ok(PathBuf::from(name))
            })
            .collect()
    }

    // The JSON decoder enforces its nesting limit. Only a direct string
    // assigned to normal_texture is evidence that two channels suffice.
    fn collect(&mut self, value: &Value, normal: bool) {
        match value {
            Value::String(id) => {
                if let Some(usage) = self.usage.get_mut(id.as_str()) {
                    usage.normal |= normal;
                    usage.other |= !normal;
                }
            }
            Value::Array(values) => {
                for item in values {
                    self.collect(item, false);
                }
            }
            Value::Object(fields) => {
                for (name, item) in fields {
                    self.collect(item, name == "normal_texture");
                }
            }
            _ => {}
        }
    }
}

#[derive(Clone, Copy)]
enum Document {
    Manifest,
    Partition,
    Content,
}

#[cfg(test)]
mod tests;
