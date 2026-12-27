//! Remembered per-source work (shader validation, program identity), so an
//! unchanged frame never re-reads WGSL text.
//!
//! A shared source is found by its allocation first: the cache holds a clone of
//! the `Arc`, so the address cannot be reused and the text cannot change while it
//! is remembered. Contents are compared only for an allocation not seen in the
//! previous pass, and are never hashed.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Passes a source stays remembered after its last use.
const IDLE_PASSES: u64 = 8;
/// Most source bytes remembered for sources the latest pass did not use.
const MAX_IDLE_BYTES: usize = 8 * 1024 * 1024;

struct Entry<V> {
    text: Arc<str>,
    used: u64,
    value: V,
}

/// An allocation known to hold the text of entry `id`.
struct Alias {
    _source: Arc<str>,
    id: u64,
    used: u64,
}

/// Interned shader sources with one value each. Equal texts share an id and a
/// value whatever their allocation.
pub struct SourceCache<V> {
    entries: BTreeMap<u64, Entry<V>>,
    aliases: HashMap<usize, Alias>,
    next_id: u64,
    pass: u64,
}

impl<V: Default> SourceCache<V> {
    /// Id of the built-in source, which is never dropped.
    pub const BUILTIN: u64 = 0;

    /// A cache whose [`Self::BUILTIN`] entry is `builtin`.
    #[must_use]
    pub fn new(builtin: &str) -> Self {
        let mut cache = Self {
            entries: BTreeMap::new(),
            aliases: HashMap::new(),
            next_id: Self::BUILTIN,
            pass: 0,
        };
        cache.id(builtin);
        cache
    }

    /// The id of the source equal to `text`, remembering it when new.
    pub fn id(&mut self, text: &str) -> u64 {
        match self.find(text) {
            Some(id) => id,
            None => self.insert(Arc::from(text)),
        }
    }

    /// [`Self::id`] of a shared source; a known allocation is not read. `None`
    /// selects the built-in source.
    pub fn shared_id(&mut self, source: Option<&Arc<str>>) -> u64 {
        let Some(source) = source else {
            return Self::BUILTIN;
        };
        let address = Arc::as_ptr(source).cast::<u8>() as usize;
        let pass = self.pass;
        if let Some(alias) = self.aliases.get_mut(&address) {
            alias.used = pass;
            let id = alias.id;
            if let Some(entry) = self.entries.get_mut(&id) {
                entry.used = pass;
                return id;
            }
        }
        let id = match self.find(source) {
            Some(id) => id,
            None => self.insert(source.clone()),
        };
        self.aliases.insert(
            address,
            Alias {
                _source: source.clone(),
                id,
                used: pass,
            },
        );
        id
    }

    /// The text and value of `id`, if it is still remembered.
    pub fn get_mut(&mut self, id: u64) -> Option<(&str, &mut V)> {
        self.entries
            .get_mut(&id)
            .map(|entry| (&*entry.text, &mut entry.value))
    }

    /// Start a pass. Sources unused for several passes are dropped, oldest first
    /// beyond the byte bound, unless `keep` holds their id.
    pub fn begin_pass(&mut self, keep: impl Fn(u64) -> bool) {
        let pass = self.pass;
        self.pass += 1;
        self.aliases.retain(|_, alias| alias.used == pass);
        let mut idle: Vec<(u64, u64, usize)> = self
            .entries
            .iter()
            .filter(|&(&id, entry)| entry.used < pass && id != Self::BUILTIN && !keep(id))
            .map(|(&id, entry)| (entry.used, id, entry.text.len()))
            .collect();
        idle.sort_unstable();
        let mut bytes: usize = idle.iter().map(|&(_, _, len)| len).sum();
        for (used, id, len) in idle {
            if pass - used >= IDLE_PASSES || bytes > MAX_IDLE_BYTES {
                self.entries.remove(&id);
                bytes -= len;
            }
        }
        let entries = &self.entries;
        self.aliases
            .retain(|_, alias| entries.contains_key(&alias.id));
    }

    /// Number of remembered sources, the built-in one included.
    #[must_use]
    #[allow(clippy::len_without_is_empty)] // Never empty: the built-in stays.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    fn find(&mut self, text: &str) -> Option<u64> {
        let pass = self.pass;
        self.entries
            .iter_mut()
            .find(|(_, entry)| *entry.text == *text)
            .map(|(&id, entry)| {
                entry.used = pass;
                id
            })
    }

    fn insert(&mut self, text: Arc<str>) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.entries.insert(
            id,
            Entry {
                text,
                used: self.pass,
                value: V::default(),
            },
        );
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_sources_share_an_id_across_allocations() {
        let mut cache = SourceCache::<()>::new("lit");
        let a: Arc<str> = Arc::from("custom");
        let b: Arc<str> = Arc::from("custom");
        let id = cache.shared_id(Some(&a));
        assert_eq!(cache.shared_id(Some(&b)), id);
        assert_eq!(cache.id("custom"), id);
        assert_eq!(cache.shared_id(None), SourceCache::<()>::BUILTIN);
        assert_eq!(cache.id("lit"), SourceCache::<()>::BUILTIN);
        assert_ne!(cache.shared_id(Some(&Arc::from("edited"))), id);
    }

    #[test]
    fn unused_sources_and_allocations_are_released() {
        let mut cache = SourceCache::<()>::new("lit");
        let source: Arc<str> = Arc::from("custom");
        let id = cache.shared_id(Some(&source));
        cache.begin_pass(|_| false);
        assert_eq!(Arc::strong_count(&source), 3, "entry and allocation");
        for _ in 0..IDLE_PASSES {
            cache.begin_pass(|_| false);
        }
        assert_eq!(Arc::strong_count(&source), 1);
        assert_eq!(cache.len(), 1, "only the built-in stays");
        assert_ne!(cache.shared_id(Some(&source)), id);
    }

    #[test]
    fn kept_sources_stay_and_idle_bytes_are_bounded() {
        let mut cache = SourceCache::<()>::new("lit");
        let kept = cache.id("kept");
        let big: Vec<String> = (0..3)
            .map(|i| format!("{i}{}", " ".repeat(MAX_IDLE_BYTES / 2)))
            .collect();
        for text in &big {
            cache.id(text);
        }
        cache.begin_pass(|id| id == kept);
        cache.begin_pass(|id| id == kept);
        assert!(
            cache.len() <= 3,
            "built-in, kept and at most one big source"
        );
        for _ in 0..IDLE_PASSES {
            cache.begin_pass(|id| id == kept);
        }
        assert_eq!(cache.id("kept"), kept);
    }
}
