//! Parallel Sprague–Grundy evaluation of impartial games.
//!
//! A position is described as a disjunctive sum of independent
//! [`Component`]s. The nimber of a sum is the XOR of the nimbers of its parts,
//! and the nimber of a component is the minimum excludant (mex) of the nimbers
//! of its options.
//!
//! [`Evaluator`] decides questions like "is the nimber zero?" (or any other
//! value) lazily: it needs one witness option wherever such an option exists,
//! looks for cached witnesses before building options it may not need, and
//! only examines all options of positions that really have the nimber in
//! question. Exact nimbers are found by asking for 0, 1, 2, … in turn. All
//! answers, including values a component was shown not to have, are cached
//! and shared by all worker threads. What a component can certify without a
//! search (its nimber, an upper bound, a mirror strategy) is used before
//! searching; see the `search` module for details.
//!
//! Every computation can be cancelled through an [`AtomicBool`]; whatever was
//! decided before cancellation stays cached and is correct.

#[cfg(test)]
mod brute_force;
mod cache;
pub mod kayles;
mod search;

use std::{
    hash::Hash,
    ops::ControlFlow,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

#[cfg(not(target_arch = "wasm32"))]
use rayon::{ThreadPool, ThreadPoolBuilder};

use cache::{Cache, Recent, Set};
pub use search::{Instant, Watch};
use search::{Options, Search, Stop};

/// One independent part of an impartial game.
pub trait Component: Clone + Send + Sync {
    /// What the cache stores a component under.
    type Key: Copy + Eq + Hash + Send + Sync;

    /// The cache key. Components with equal keys must be the same game;
    /// keys that are equal whenever the games are (canonical forms) make
    /// the cache far more effective but are not required for correctness.
    fn key(&self) -> Self::Key;

    /// All options of this component. Each option is the disjunctive sum of
    /// the listed components; the empty sum is the terminal position.
    fn options(&self) -> Vec<Vec<Self>>;

    /// Generates the options one at a time until `visit` breaks, so that a
    /// search needing only one suitable option can skip building the rest.
    fn visit_options(&self, visit: &mut dyn FnMut(Vec<Self>) -> ControlFlow<()>) {
        for option in self.options() {
            if visit(option).is_break() {
                return;
            }
        }
    }

    /// The nimber, if it is known without searching (for example a heap).
    fn known_nimber(&self) -> Option<usize> {
        None
    }

    /// An upper bound on the nimber, if the game has a cheap one, such as the
    /// length of its longest play. It must never be below the nimber: the
    /// search rejects larger values without searching, and takes the bound
    /// for the nimber once every smaller value is the nimber of an option.
    fn nimber_bound(&self) -> usize {
        usize::MAX
    }

    /// A rough measure of how expensive the component is to evaluate, such as
    /// its number of nodes. Of the parts of a sum, the heaviest is searched
    /// lazily and the others are evaluated exhaustively.
    fn weight(&self) -> usize {
        0
    }

    /// A cheap hash, equal for components with equal keys, if the component
    /// type has one. It lets searches skip options that cannot be cached yet
    /// without building them (see [`Self::visit_options_where`]).
    fn invariant(&self) -> Option<u64> {
        None
    }

    /// Visits options that may be cached, until `visit` breaks: options with a
    /// component whose [`invariant`](Self::invariant) is not `wanted` can be
    /// skipped without being built. This is a shortcut, so implementations
    /// may skip any option; the default visits none.
    fn visit_options_where(
        &self,
        wanted: &dyn Fn(u64) -> bool,
        visit: &mut dyn FnMut(Vec<Self>) -> ControlFlow<()>,
    ) {
        let _ = (wanted, visit);
    }

    /// A cheap certificate that the nimber is zero, typically a mirror
    /// strategy. Implementations must never guess: `false` means "unknown".
    fn is_zero_by_symmetry(&self) -> bool {
        false
    }
}

/// Sorts `parts` and removes equal pairs: `G + G` has nimber zero.
pub fn cancel_pairs<C: Ord>(parts: &mut Vec<C>) {
    parts.sort_unstable();
    let mut kept = 0;
    let mut i = 0;
    while i < parts.len() {
        if i + 1 < parts.len() && parts[i] == parts[i + 1] {
            i += 2;
        } else {
            parts.swap(kept, i);
            kept += 1;
            i += 1;
        }
    }
    parts.truncate(kept);
}

/// Returned when a computation was cancelled through its cancel flag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cancelled;

/// Search statistics since the evaluator was created or last cleared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Components with a cached nimber.
    pub cached: usize,
    /// Searches that had to examine every option of a component (no cached
    /// witness settled them).
    pub expanded: usize,
    /// Searches repeated because another worker was still busy with the same
    /// component.
    pub duplicated: usize,
    /// Components resolved by [`Component::is_zero_by_symmetry`].
    pub symmetric: usize,
    /// Questions "does this component have nimber `t`?" that were searched
    /// (not answered from the cache).
    pub searched: usize,
}

#[derive(Default)]
struct Counters {
    expanded: AtomicUsize,
    duplicated: AtomicUsize,
    symmetric: AtomicUsize,
    searched: AtomicUsize,
}

/// Memoised, multi-threaded nimber computation for one component type.
///
/// All methods take `&self`, so one evaluator can be shared (e.g. in an
/// `Arc`) by several concurrent computations, which then share their results.
pub struct Evaluator<C: Component> {
    cache: Cache<C::Key>,
    /// Components some worker is deciding right now.
    active: Set<C::Key>,
    /// The invariants of all components whose nimber was computed here.
    invariants: Set<u64>,
    /// The options of components recently expanded but left undecided.
    kept: Recent<C::Key, Options<C>>,
    pool: ThreadPool,
    parallel_depth: usize,
    stats: Counters,
}

impl<C: Component> Default for Evaluator<C> {
    fn default() -> Self {
        Self::new()
    }
}

impl<C: Component> Evaluator<C> {
    /// An evaluator using all available cores.
    pub fn new() -> Self {
        Self::with_threads(std::thread::available_parallelism().map_or(1, |n| n.get()))
    }

    pub fn with_threads(threads: usize) -> Self {
        Self {
            cache: Cache::new(),
            active: Set::new(),
            invariants: Set::new(),
            kept: Recent::new(KEPT_LISTS),
            pool: build_pool(threads),
            parallel_depth: default_parallel_depth(threads),
            stats: Counters::default(),
        }
    }

    /// Changes the number of worker threads, keeping the cache.
    pub fn set_threads(&mut self, threads: usize) {
        self.pool = build_pool(threads);
        self.parallel_depth = default_parallel_depth(threads);
    }

    pub fn threads(&self) -> usize {
        self.pool.current_num_threads()
    }

    /// How many levels of the search tree examine options in parallel; deeper
    /// levels are searched sequentially by whichever worker reaches them.
    /// Zero searches sequentially.
    pub fn set_parallel_depth(&mut self, depth: usize) {
        self.parallel_depth = depth;
    }

    /// Whether the sum of `parts` has nimber `target`. Asking whether a
    /// position is zero is typically much cheaper than computing its nimber.
    pub fn has_nimber(&self, parts: &[C], target: usize) -> bool {
        self.try_has_nimber(parts, target, &AtomicBool::new(false))
            .expect("not cancelled")
    }

    /// Like [`Self::has_nimber`], but gives up once `cancel` is set.
    /// Everything decided before cancellation stays cached.
    pub fn try_has_nimber(
        &self,
        parts: &[C],
        target: usize,
        cancel: &AtomicBool,
    ) -> Result<bool, Cancelled> {
        let search = Search {
            eval: self,
            watch: (),
        };
        self.pool
            .install(|| search.has_nimber(parts, target, &Stop::root(cancel)))
    }

    /// The nimber of the sum of `parts`.
    pub fn nimber(&self, parts: &[C]) -> usize {
        self.try_nimber(parts, &AtomicBool::new(false))
            .expect("not cancelled")
    }

    /// The nimber of the sum of `parts`, giving up once `cancel` is set.
    /// Everything decided before cancellation stays cached.
    pub fn try_nimber(&self, parts: &[C], cancel: &AtomicBool) -> Result<usize, Cancelled> {
        let search = Search {
            eval: self,
            watch: (),
        };
        self.pool
            .install(|| search.nimber(parts, &Stop::root(cancel)))
    }

    /// Like [`Self::nimber`], reporting every step of the search to `watch`.
    /// Unless the watcher allows it ([`Watch::PARALLEL`]), the search runs
    /// sequentially, so the steps come in one definite order: with an empty
    /// cache, the same steps as [`Self::nimber`] on an evaluator with one
    /// thread.
    pub fn watch_nimber(&self, parts: &[C], watch: &impl Watch<C>) -> usize {
        let search = Search { eval: self, watch };
        self.pool
            .install(|| search.nimber(parts, &Stop::root(&AtomicBool::new(false))))
            .expect("not cancelled")
    }

    /// Like [`Self::has_nimber`], reporting every step of the search to
    /// `watch` (see [`Self::watch_nimber`]).
    pub fn watch_has_nimber(&self, parts: &[C], target: usize, watch: &impl Watch<C>) -> bool {
        let search = Search { eval: self, watch };
        self.pool
            .install(|| search.has_nimber(parts, target, &Stop::root(&AtomicBool::new(false))))
            .expect("not cancelled")
    }

    /// The nimber of the sum of `parts` if every part is already cached.
    pub fn cached_nimber(&self, parts: &[C]) -> Option<usize> {
        parts.iter().try_fold(0, |nimber, part| {
            Some(
                nimber
                    ^ part
                        .known_nimber()
                        .or_else(|| self.cache.get(&part.key()))?,
            )
        })
    }

    pub fn stats(&self) -> Stats {
        let load = |counter: &AtomicUsize| counter.load(Ordering::Relaxed);
        Stats {
            cached: self.cache.len(),
            expanded: load(&self.stats.expanded),
            duplicated: load(&self.stats.duplicated),
            symmetric: load(&self.stats.symmetric),
            searched: load(&self.stats.searched),
        }
    }

    /// Forgets everything cached, frees the memory and resets the statistics.
    /// Computations running meanwhile stay correct but lose their progress.
    pub fn clear(&self) {
        self.cache.clear();
        self.invariants.clear();
        self.kept.clear();
        let Counters {
            expanded,
            duplicated,
            symmetric,
            searched,
        } = &self.stats;
        for counter in [expanded, duplicated, symmetric, searched] {
            counter.store(0, Ordering::Relaxed);
        }
    }

    /// The key of every cached component with its nimber, e.g. for
    /// persisting the cache. Values a component is only known not to have
    /// are not included.
    pub fn entries(&self) -> Vec<(C::Key, usize)> {
        self.cache.entries()
    }

    /// Records a known nimber, e.g. when restoring a persisted cache.
    ///
    /// Restored entries answer questions about those components directly,
    /// but are not used as witnesses before options are built, since the
    /// invariant of a bare key is unknown; [`Self::insert_component`] avoids
    /// that.
    pub fn insert(&self, key: C::Key, nimber: usize) {
        self.cache.publish(key, nimber);
    }

    /// Records the known nimber of `component`.
    pub fn insert_component(&self, component: &C, nimber: usize) {
        self.publish(component, component.key(), nimber);
    }

    fn publish(&self, component: &C, key: C::Key, nimber: usize) {
        self.cache.publish(key, nimber);
        if let Some(invariant) = component.invariant() {
            self.invariants.insert(invariant);
        }
    }
}

/// How many option lists of undecided components an evaluator keeps.
const KEPT_LISTS: usize = 1024;

/// Deep games recurse deeply: give the workers room.
#[cfg(not(target_arch = "wasm32"))]
const STACK_SIZE: usize = 64 << 20;

#[cfg(not(target_arch = "wasm32"))]
fn build_pool(threads: usize) -> ThreadPool {
    ThreadPoolBuilder::new()
        .num_threads(threads.max(1))
        .stack_size(STACK_SIZE)
        .thread_name(|i| format!("impartial-{i}"))
        .build()
        .expect("failed to build the evaluator thread pool")
}

/// WebAssembly without threads: no pool, everything runs on the caller's
/// thread and the search stays sequential.
#[cfg(target_arch = "wasm32")]
struct ThreadPool;

#[cfg(target_arch = "wasm32")]
impl ThreadPool {
    fn install<R>(&self, op: impl FnOnce() -> R) -> R {
        op()
    }

    fn current_num_threads(&self) -> usize {
        1
    }
}

#[cfg(target_arch = "wasm32")]
fn build_pool(_threads: usize) -> ThreadPool {
    ThreadPool
}

fn default_parallel_depth(threads: usize) -> usize {
    if threads <= 1 || cfg!(target_arch = "wasm32") {
        0
    } else {
        usize::MAX
    }
}

/// A growable bit set of reachable nimbers.
#[derive(Default)]
struct NimberSet {
    words: Vec<u64>,
}

impl NimberSet {
    fn contains(&self, nimber: usize) -> bool {
        self.words
            .get(nimber / 64)
            .is_some_and(|word| word >> (nimber % 64) & 1 == 1)
    }

    fn insert(&mut self, nimber: usize) {
        let word = nimber / 64;
        if word >= self.words.len() {
            self.words.resize(word + 1, 0);
        }
        self.words[word] |= 1 << (nimber % 64);
    }

    /// The members below 64 as a bit mask.
    fn low_bits(&self) -> u64 {
        self.words.first().copied().unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs_cancel() {
        let mut parts = vec![3, 1, 3, 2, 3, 1];
        cancel_pairs(&mut parts);
        assert_eq!(parts, vec![2, 3]);
    }

    #[test]
    fn nimber_set() {
        let mut set = NimberSet::default();
        assert!(!set.contains(0));
        [0, 2, 64, 200].into_iter().for_each(|n| set.insert(n));
        for n in 0..300 {
            assert_eq!(set.contains(n), [0, 2, 64, 200].contains(&n), "{n}");
        }
    }
}
