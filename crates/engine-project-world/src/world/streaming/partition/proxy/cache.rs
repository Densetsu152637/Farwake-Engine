//! Content-addressed cache for decoded, cell-local proxy geometry.
use super::{MAX_MESH_CACHE, codec, storage::Storage};
use crate::content::{Mesh, Vertex, decode_mesh};
use crate::{Result, confined_file, schema::read_bounded};
use bevy_ecs::prelude::Resource;
use engine_core::EngineApp;
use engine_streaming::HlodProxy;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(test)]
mod tests;

pub(super) type MeshCache = BTreeMap<String, (Arc<Mesh>, u64)>;

pub(super) fn lookup(cache: &mut MeshCache, key: &str, clock: u64) -> Option<Arc<Mesh>> {
    let (mesh, used) = cache.get_mut(key)?;
    *used = clock;
    Some(mesh.clone())
}

pub(super) fn evict(cache: &mut MeshCache, pinned: impl Fn(&str) -> bool) -> Option<Arc<Mesh>> {
    let victim = cache
        .iter()
        .filter(|(key, _)| !pinned(key))
        .min_by_key(|(_, (_, used))| *used)
        .map(|(key, _)| key.clone())?;
    cache.remove(&victim).map(|(mesh, _)| mesh)
}

// Keep the read time with the exact bytes used for the key. A cache hit drops
// this snapshot without reporting a source decode.
struct MeshSource<'a> {
    path: &'a Path,
    bytes: Vec<u8>,
    read_time: Option<Duration>,
}

impl<'a> MeshSource<'a> {
    fn read(path: &'a Path) -> Result<Self> {
        let started = EngineApp::load_timing_enabled().then(Instant::now);
        let bytes = read_bounded(path, 64 * 1024 * 1024);
        let read_time = started.map(|start| start.elapsed());
        if let Some(read) = read_time
            && bytes.is_err()
        {
            EngineApp::record_load_timing("mesh", path, read, Duration::ZERO, false);
        }
        Ok(Self {
            path,
            bytes: bytes?,
            read_time,
        })
    }

    fn decode(self) -> Result<Mesh> {
        let timing = self.read_time.map(|read| (read, Instant::now()));
        let mesh = decode_mesh(&self.bytes);
        if let Some((read, started)) = timing {
            EngineApp::record_load_timing("mesh", self.path, read, started.elapsed(), mesh.is_ok());
        }
        mesh
    }
}

/// Cumulative work for one cache lifetime. Bytes exclude filesystem metadata.
#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
pub struct ProxyCacheStats {
    /// Bytes read from proxy meshes and scene documents.
    pub source_bytes: u64,
    /// Bytes read from disk entries, including rejected payloads.
    pub disk_read_bytes: u64,
    /// Bytes successfully published.
    pub disk_write_bytes: u64,
    /// Source format decodes.
    pub parses: u64,
    /// Decodes avoided by disk reuse.
    pub disk_hits: u64,
    /// Decodes avoided by sharing an existing mesh.
    pub ram_hits: u64,
    /// Bypassed cache operations due to missing inputs or unusable storage.
    pub bypasses: u64,
    /// Capacity of retained mesh buffers in bytes.
    pub retained_bytes: u64,
}

/// Optional world resource. Install before streaming to share a byte-bounded
/// proxy LRU across partitions and persist validated meshes across restarts.
#[derive(Resource)]
pub struct ProxyCache {
    storage: Option<Storage>,
    memory: MeshCache,
    limit: u64,
    clock: u64,
    stats: ProxyCacheStats,
}

impl ProxyCache {
    /// Open an existing, dedicated host-owned directory with exclusive access.
    /// Unavailable storage falls back to RAM. A zero budget disables that tier.
    pub fn new(directory: &Path, ram_bytes: u64, disk_bytes: u64) -> Self {
        Self {
            storage: Storage::open(directory, disk_bytes).ok(),
            memory: MeshCache::new(),
            limit: ram_bytes,
            clock: 0,
            stats: ProxyCacheStats::default(),
        }
    }

    /// Whether the cache acquired a writable disk store.
    pub fn disk_available(&self) -> bool {
        self.storage.is_some()
    }

    /// Snapshot work and residency counters.
    pub fn stats(&self) -> ProxyCacheStats {
        self.stats
    }

    /// Resolve a cell's selected HLOD level. Recheck source bytes on each
    /// request, including RAM hits. Already displayed proxies need no request.
    /// Load timing records failed source reads and actual source decodes.
    /// It excludes scene reads, hashing, cache access and cache hits.
    ///
    /// # Errors
    ///
    /// Returns source mesh path, read and decode errors. A missing scene
    /// prevents reuse but does not prevent displaying a valid proxy.
    pub fn load(
        &mut self,
        project: &Path,
        scene: &Path,
        proxy: &HlodProxy,
        level: usize,
    ) -> Result<Arc<Mesh>> {
        let file = confined_file(project, Path::new(proxy.level_file(level)))?;
        let source = MeshSource::read(&file)?;
        self.stats.source_bytes += source.bytes.len() as u64;
        let revision =
            confined_file(project, scene).and_then(|path| read_bounded(&path, 16 * 1024 * 1024));
        let Ok(revision) = revision else {
            self.stats.bypasses += 1;
            self.stats.parses += 1;
            return source.decode().map(Arc::new);
        };
        self.stats.source_bytes += revision.len() as u64;
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"engine-hlod-mesh-v1");
        hasher.update(blake3::hash(project.as_os_str().as_encoded_bytes()).as_bytes());
        hasher.update(blake3::hash(scene.as_os_str().as_encoded_bytes()).as_bytes());
        hasher.update(blake3::hash(file.as_os_str().as_encoded_bytes()).as_bytes());
        hasher.update(blake3::hash(&revision).as_bytes());
        hasher.update(blake3::hash(&source.bytes).as_bytes());
        hasher.update(&serde_json::to_vec(&(proxy, level))?);
        let key = hasher.finalize();
        let name = key.to_string();
        self.clock += 1;
        if let Some(mesh) = lookup(&mut self.memory, &name, self.clock) {
            self.stats.ram_hits += 1;
            return Ok(mesh);
        }
        let mesh = Arc::new(self.resolve(key, source)?);
        self.retain(name, &mesh);
        Ok(mesh)
    }

    fn resolve(&mut self, key: blake3::Hash, source: MeshSource<'_>) -> Result<Mesh> {
        if let Some(storage) = &self.storage
            && let Ok(entry) = storage.read(key)
        {
            self.stats.disk_read_bytes += entry.len() as u64;
            if let Some(mesh) = codec::decode(key, &entry) {
                self.stats.disk_hits += 1;
                return Ok(mesh);
            }
        }
        self.stats.parses += 1;
        let mesh = source.decode()?;
        match self.storage.as_ref().map(|disk| disk.write(key, &mesh)) {
            Some(Ok(size)) => self.stats.disk_write_bytes += size,
            _ => self.stats.bypasses += 1,
        }
        Ok(mesh)
    }

    fn retain(&mut self, name: String, mesh: &Arc<Mesh>) {
        let size = capacity(mesh);
        if size > self.limit {
            return;
        }
        while self.stats.retained_bytes > self.limit - size || self.memory.len() >= MAX_MESH_CACHE {
            let Some(victim) = evict(&mut self.memory, |_| false) else {
                return;
            };
            self.stats.retained_bytes -= capacity(&victim);
        }
        self.memory.insert(name, (mesh.clone(), self.clock));
        self.stats.retained_bytes += size;
    }
}

fn capacity(mesh: &Mesh) -> u64 {
    (mesh.vertices.capacity() * size_of::<Vertex>()
        + mesh.normals.capacity() * size_of::<[f32; 3]>()
        + mesh.uv2.capacity() * size_of::<[f32; 2]>()
        + mesh.indices.capacity() * size_of::<u32>()) as u64
}
