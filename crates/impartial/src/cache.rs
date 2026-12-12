//! A sharded map from component keys to what is known about their nimbers:
//! the nimber itself, values it is known not to be, or that a worker is
//! computing it.

use std::{
    collections::{HashMap, HashSet},
    hash::{BuildHasher, Hash},
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicUsize, Ordering},
    },
};

use rustc_hash::FxBuildHasher;

const SHARDS: usize = 1024;
/// Marks a component claimed by a worker that has not finished it yet.
const BUSY: u32 = u32::MAX;
/// Set on entries that hold a mask of values the nimber is known not to be
/// instead of the nimber itself.
const EXCLUDED: u32 = 1 << 31;
/// Exclusions are only recorded for values below this, so that a mask never
/// equals [`BUSY`].
pub(crate) const EXCLUDABLE: usize = 30;

/// What the cache knows about a component.
pub(crate) enum Known {
    Nimber(usize),
    /// Bit `v` is set if the nimber is known not to be `v`.
    Excluded(u32),
    Unknown,
}

fn is_nimber(value: u32) -> bool {
    value & EXCLUDED == 0
}

pub(crate) enum Probe {
    /// The caller now owns the component and must publish or release it.
    Claimed,
    /// Another worker is expanding the component.
    Busy,
    Done(usize),
}

pub(crate) struct Cache<K> {
    shards: Box<[Mutex<HashMap<K, u32, FxBuildHasher>>]>,
    done: AtomicUsize,
}

impl<K: Copy + Eq + Hash> Cache<K> {
    pub fn new() -> Self {
        Self {
            shards: (0..SHARDS).map(|_| Mutex::default()).collect(),
            done: AtomicUsize::new(0),
        }
    }

    fn shard(&self, key: &K) -> MutexGuard<'_, HashMap<K, u32, FxBuildHasher>> {
        // The maps index buckets with the low bits and tag them with the top
        // bits of the same hash, so shards are chosen from the middle bits.
        let hash = FxBuildHasher.hash_one(key);
        self.shards[(hash >> 32) as usize % SHARDS]
            .lock()
            .expect("cache shard poisoned")
    }

    pub fn claim(&self, key: K) -> Probe {
        let mut shard = self.shard(&key);
        match shard.get(&key) {
            Some(&BUSY) => Probe::Busy,
            Some(&nimber) if is_nimber(nimber) => Probe::Done(nimber as usize),
            _ => {
                shard.insert(key, BUSY);
                Probe::Claimed
            }
        }
    }

    pub fn get(&self, key: &K) -> Option<usize> {
        match self.shard(key).get(key) {
            Some(&nimber) if is_nimber(nimber) => Some(nimber as usize),
            _ => None,
        }
    }

    pub fn known(&self, key: &K) -> Known {
        match self.shard(key).get(key) {
            Some(&BUSY) | None => Known::Unknown,
            Some(&nimber) if is_nimber(nimber) => Known::Nimber(nimber as usize),
            Some(&mask) => Known::Excluded(mask & !EXCLUDED),
        }
    }

    /// Records that the nimber is not `value`, unless more is known already.
    pub fn exclude(&self, key: K, value: usize) {
        if value >= EXCLUDABLE {
            return;
        }
        let mut shard = self.shard(&key);
        let entry = shard.entry(key).or_insert(EXCLUDED);
        if *entry != BUSY && !is_nimber(*entry) {
            *entry |= 1 << value;
        }
    }

    pub fn publish(&self, key: K, nimber: usize) {
        let nimber = u32::try_from(nimber).expect("nimber exceeds 2^31");
        assert!(is_nimber(nimber), "nimber exceeds 2^31");
        if !matches!(self.shard(&key).insert(key, nimber), Some(old) if old != BUSY && is_nimber(old))
        {
            self.done.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Drops the claim of an abandoned (cancelled) expansion.
    pub fn release(&self, key: &K) {
        let mut shard = self.shard(key);
        if shard.get(key) == Some(&BUSY) {
            shard.remove(key);
        }
    }

    pub fn len(&self) -> usize {
        self.done.load(Ordering::Relaxed)
    }

    pub fn clear(&self) {
        for shard in &self.shards {
            shard.lock().expect("cache shard poisoned").clear();
        }
        self.done.store(0, Ordering::Relaxed);
    }

    pub fn entries(&self) -> Vec<(K, usize)> {
        let mut entries = Vec::new();
        for shard in &self.shards {
            let shard = shard.lock().expect("cache shard poisoned");
            entries.extend(
                shard
                    .iter()
                    .filter(|&(_, &nimber)| is_nimber(nimber))
                    .map(|(&key, &nimber)| (key, nimber as usize)),
            );
        }
        entries
    }
}

/// A sharded set, e.g. of the components a search is currently deciding (so
/// that other workers can postpone them instead of repeating the work).
pub(crate) struct Set<K> {
    shards: Box<[Mutex<HashSet<K, FxBuildHasher>>]>,
}

impl<K: Copy + Eq + Hash> Set<K> {
    pub fn new() -> Self {
        Self {
            shards: (0..SHARDS).map(|_| Mutex::default()).collect(),
        }
    }

    fn shard(&self, key: &K) -> MutexGuard<'_, HashSet<K, FxBuildHasher>> {
        let hash = FxBuildHasher.hash_one(key);
        self.shards[(hash >> 32) as usize % SHARDS]
            .lock()
            .expect("set shard poisoned")
    }

    /// Adds `key`, returning `false` if it was present already.
    pub fn insert(&self, key: K) -> bool {
        self.shard(&key).insert(key)
    }

    pub fn contains(&self, key: &K) -> bool {
        self.shard(key).contains(key)
    }

    pub fn remove(&self, key: &K) {
        self.shard(key).remove(key);
    }

    pub fn clear(&self) {
        for shard in &self.shards {
            shard.lock().expect("set shard poisoned").clear();
        }
    }
}
