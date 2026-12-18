//! Sharded concurrent maps: what is known about the nimber of each component,
//! and which components a worker is currently deciding.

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
/// Set on entries that hold a mask of values the nimber is known not to be
/// instead of the nimber itself.
const EXCLUDED: u64 = 1 << 63;
/// Exclusions are recorded for values below this.
pub(crate) const EXCLUDABLE: usize = 63;

/// What the cache knows about a component.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Known {
    Nimber(usize),
    /// Bit `v` is set if the nimber is known not to be `v`.
    Excluded(u64),
}

impl Known {
    fn decode(value: u64) -> Self {
        if value & EXCLUDED == 0 {
            Known::Nimber(value as usize)
        } else {
            Known::Excluded(value & !EXCLUDED)
        }
    }

    /// Whether the nimber is known to be `value` (`Some(true)`) or known not
    /// to be (`Some(false)`).
    pub fn is(self, value: usize) -> Option<bool> {
        match self {
            Known::Nimber(nimber) => Some(nimber == value),
            Known::Excluded(mask) => {
                (value < EXCLUDABLE && mask >> value & 1 == 1).then_some(false)
            }
        }
    }
}

/// The nimber of a component that is at most `bound` and none of the values
/// whose bits are set in `excluded`, if that leaves exactly one value (and
/// `excluded` says anything at all).
pub(crate) fn only_candidate(excluded: u64, bound: usize) -> Option<usize> {
    if excluded == 0 || bound >= EXCLUDABLE {
        return None;
    }
    let candidates = !excluded & (u64::MAX >> (63 - bound));
    candidates
        .is_power_of_two()
        .then(|| candidates.trailing_zeros() as usize)
}

fn shard_index<K: Hash>(key: &K) -> usize {
    // Hash maps index buckets with the low bits and tag them with the top bits
    // of the same hash, so shards are chosen from the middle bits.
    (FxBuildHasher.hash_one(key) >> 32) as usize % SHARDS
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic in a component's code cannot leave a map half updated: every
    // critical section is a single map operation. Keep going after one.
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Nimbers and exclusions by component key. Entries only ever gain
/// information: an exclusion mask grows until it is replaced by the nimber.
pub(crate) struct Cache<K> {
    shards: Box<[Mutex<HashMap<K, u64, FxBuildHasher>>]>,
    nimbers: AtomicUsize,
}

impl<K: Copy + Eq + Hash> Cache<K> {
    pub fn new() -> Self {
        Self {
            shards: (0..SHARDS).map(|_| Mutex::default()).collect(),
            nimbers: AtomicUsize::new(0),
        }
    }

    fn shard(&self, key: &K) -> MutexGuard<'_, HashMap<K, u64, FxBuildHasher>> {
        lock(&self.shards[shard_index(key)])
    }

    pub fn get(&self, key: &K) -> Option<usize> {
        match self.known(key)? {
            Known::Nimber(nimber) => Some(nimber),
            Known::Excluded(_) => None,
        }
    }

    pub fn known(&self, key: &K) -> Option<Known> {
        self.shard(key).get(key).map(|&value| Known::decode(value))
    }

    /// Records that the nimber is none of the values whose bits are set in
    /// `mask` (bits from [`EXCLUDABLE`] on are ignored), unless the nimber is
    /// known already. Returns all values now recorded as excluded.
    pub fn exclude(&self, key: K, mask: u64) -> u64 {
        let mask = mask & !EXCLUDED;
        if mask == 0 {
            return 0;
        }
        let mut shard = self.shard(&key);
        let entry = shard.entry(key).or_insert(EXCLUDED);
        if *entry & EXCLUDED == 0 {
            return 0;
        }
        *entry |= mask;
        *entry & !EXCLUDED
    }

    pub fn publish(&self, key: K, nimber: usize) {
        let value = u64::try_from(nimber)
            .ok()
            .filter(|value| value & EXCLUDED == 0)
            .expect("nimber exceeds 2^63");
        let old = self.shard(&key).insert(key, value);
        if old.is_none_or(|old| old & EXCLUDED != 0) {
            self.nimbers.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// The number of components with a known nimber.
    pub fn len(&self) -> usize {
        self.nimbers.load(Ordering::Relaxed)
    }

    pub fn clear(&self) {
        for shard in &self.shards {
            let mut shard = lock(shard);
            shard.clear();
            shard.shrink_to_fit();
        }
        self.nimbers.store(0, Ordering::Relaxed);
    }

    pub fn entries(&self) -> Vec<(K, usize)> {
        let mut entries = Vec::with_capacity(self.len());
        for shard in &self.shards {
            entries.extend(lock(shard).iter().filter_map(|(&key, &value)| {
                match Known::decode(value) {
                    Known::Nimber(nimber) => Some((key, nimber)),
                    Known::Excluded(_) => None,
                }
            }));
        }
        entries
    }
}

/// A table that forgets: a value replaces whatever shares its slot, so the
/// table holds recent values and never grows.
pub(crate) struct Recent<K, V> {
    slots: Box<[Slot<K, V>]>,
}

type Slot<K, V> = Mutex<Option<(K, V)>>;

impl<K: Copy + Eq + Hash, V> Recent<K, V> {
    pub fn new(slots: usize) -> Self {
        Self {
            slots: (0..slots).map(|_| Mutex::default()).collect(),
        }
    }

    fn slot(&self, key: &K) -> MutexGuard<'_, Option<(K, V)>> {
        lock(&self.slots[FxBuildHasher.hash_one(key) as usize % self.slots.len()])
    }

    pub fn put(&self, key: K, value: V) {
        *self.slot(&key) = Some((key, value));
    }

    /// Removes and returns the value of `key`, if the table still has it.
    pub fn take(&self, key: &K) -> Option<V> {
        let mut slot = self.slot(key);
        match slot.take() {
            Some((found, value)) if found == *key => Some(value),
            other => {
                *slot = other;
                None
            }
        }
    }

    pub fn clear(&self) {
        for slot in &self.slots {
            *lock(slot) = None;
        }
    }
}

/// A sharded concurrent set.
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
        lock(&self.shards[shard_index(key)])
    }

    /// Adds `key`, returning `false` if it was present already.
    pub fn insert(&self, key: K) -> bool {
        self.shard(&key).insert(key)
    }

    pub fn contains(&self, key: &K) -> bool {
        self.shard(key).contains(key)
    }

    /// Adds `key` until the returned guard is dropped, or returns `None` if
    /// it is present already.
    pub fn claim(&self, key: K) -> Option<Claim<'_, K>> {
        self.insert(key).then(|| Claim { set: self, key })
    }

    pub fn clear(&self) {
        for shard in &self.shards {
            let mut shard = lock(shard);
            shard.clear();
            shard.shrink_to_fit();
        }
    }
}

/// Removes its key from the set when dropped, also on cancellation or panic.
pub(crate) struct Claim<'a, K: Copy + Eq + Hash> {
    set: &'a Set<K>,
    key: K,
}

impl<K: Copy + Eq + Hash> Drop for Claim<'_, K> {
    fn drop(&mut self) {
        self.set.shard(&self.key).remove(&self.key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exclusions_grow_until_the_nimber_is_known() {
        let cache = Cache::new();
        assert_eq!(cache.known(&7), None);
        assert_eq!(cache.exclude(7, 1 << 0), 0b001);
        assert_eq!(cache.exclude(7, 1 << 2 | 1 << EXCLUDABLE), 0b101);
        assert_eq!(cache.exclude(8, 0), 0);
        assert_eq!(cache.known(&8), None);
        assert_eq!(cache.known(&7), Some(Known::Excluded(0b101)));
        assert_eq!(cache.known(&7).unwrap().is(2), Some(false));
        assert_eq!(cache.known(&7).unwrap().is(1), None);
        assert_eq!(cache.get(&7), None);
        assert_eq!(cache.len(), 0);
        assert!(cache.entries().is_empty());

        cache.publish(7, 1);
        assert_eq!(cache.exclude(7, 1 << 1), 0);
        assert_eq!(cache.known(&7), Some(Known::Nimber(1)));
        assert_eq!(cache.len(), 1);
        cache.publish(7, 1);
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.entries(), vec![(7, 1)]);

        cache.clear();
        assert_eq!(cache.len(), 0);
        assert_eq!(cache.known(&7), None);
    }

    #[test]
    fn large_nimbers_round_trip() {
        let cache = Cache::new();
        cache.publish(1u8, (1 << 62) + 5);
        assert_eq!(cache.get(&1), Some((1 << 62) + 5));
    }

    #[test]
    fn bounds_and_exclusions_leave_one_candidate() {
        assert_eq!(only_candidate(0, 0), None);
        assert_eq!(only_candidate(0, 1), None);
        assert_eq!(only_candidate(0b01, 1), Some(1));
        assert_eq!(only_candidate(0b10, 1), Some(0));
        assert_eq!(only_candidate(0b1011, 3), Some(2));
        assert_eq!(only_candidate(0b1011, 4), None);
        // Excluded values above the bound do not matter.
        assert_eq!(only_candidate(0b1_0011, 2), Some(2));
        let all_but_top = (1 << (EXCLUDABLE - 1)) - 1;
        assert_eq!(
            only_candidate(all_but_top, EXCLUDABLE - 1),
            Some(EXCLUDABLE - 1)
        );
        // Values from `EXCLUDABLE` on cannot be excluded.
        assert_eq!(only_candidate(u64::MAX >> 1, EXCLUDABLE), None);
        assert_eq!(only_candidate(u64::MAX >> 1, usize::MAX), None);
    }

    #[test]
    fn recent_values_replace_older_ones() {
        let recent = Recent::new(1);
        assert_eq!(recent.take(&1), None);
        recent.put(1, "one");
        assert_eq!(recent.take(&2), None);
        assert_eq!(recent.take(&1), Some("one"));
        assert_eq!(recent.take(&1), None);
        recent.put(1, "one");
        recent.put(2, "two");
        assert_eq!(recent.take(&1), None);
        assert_eq!(recent.take(&2), Some("two"));
        recent.put(2, "two");
        recent.clear();
        assert_eq!(recent.take(&2), None);
    }

    #[test]
    fn claims_release_on_drop() {
        let set = Set::new();
        let claim = set.claim(3).unwrap();
        assert!(set.claim(3).is_none());
        assert!(set.contains(&3));
        drop(claim);
        assert!(!set.contains(&3));
        assert!(set.claim(3).is_some());
    }
}
