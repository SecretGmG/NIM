//! A sharded map from components to nimbers that also tracks components
//! currently being expanded.

use std::{
    collections::HashMap,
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

pub(crate) enum Probe {
    /// The caller now owns the component and must publish or release it.
    Claimed,
    /// Another worker is expanding the component.
    Busy,
    Done(usize),
}

pub(crate) struct Cache<C> {
    shards: Box<[Mutex<HashMap<C, u32, FxBuildHasher>>]>,
    done: AtomicUsize,
}

impl<C: Eq + Hash + Clone> Cache<C> {
    pub fn new() -> Self {
        Self {
            shards: (0..SHARDS).map(|_| Mutex::default()).collect(),
            done: AtomicUsize::new(0),
        }
    }

    fn shard(&self, component: &C) -> MutexGuard<'_, HashMap<C, u32, FxBuildHasher>> {
        // The maps index buckets with the low bits and tag them with the top
        // bits of the same hash, so shards are chosen from the middle bits.
        let hash = FxBuildHasher.hash_one(component);
        self.shards[(hash >> 32) as usize % SHARDS]
            .lock()
            .expect("cache shard poisoned")
    }

    pub fn claim(&self, component: &C) -> Probe {
        let mut shard = self.shard(component);
        match shard.get(component) {
            Some(&BUSY) => Probe::Busy,
            Some(&nimber) => Probe::Done(nimber as usize),
            None => {
                shard.insert(component.clone(), BUSY);
                Probe::Claimed
            }
        }
    }

    pub fn get(&self, component: &C) -> Option<usize> {
        match self.shard(component).get(component) {
            Some(&BUSY) | None => None,
            Some(&nimber) => Some(nimber as usize),
        }
    }

    pub fn publish(&self, component: C, nimber: usize) {
        let nimber = u32::try_from(nimber).expect("nimber exceeds u32");
        assert_ne!(nimber, BUSY, "nimber exceeds u32");
        if let None | Some(BUSY) = self.shard(&component).insert(component, nimber) {
            self.done.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Drops the claim of an abandoned (cancelled) expansion.
    pub fn release(&self, component: &C) {
        let mut shard = self.shard(component);
        if shard.get(component) == Some(&BUSY) {
            shard.remove(component);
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

    pub fn entries(&self) -> Vec<(C, usize)> {
        let mut entries = Vec::new();
        for shard in &self.shards {
            let shard = shard.lock().expect("cache shard poisoned");
            entries.extend(
                shard
                    .iter()
                    .filter(|&(_, &nimber)| nimber != BUSY)
                    .map(|(component, &nimber)| (component.clone(), nimber as usize)),
            );
        }
        entries
    }
}
