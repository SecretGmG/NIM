//! Parallel Sprague–Grundy evaluation of impartial games.
//!
//! A position is described as a disjunctive sum of independent
//! [`Component`]s. The nimber of a sum is the XOR of the nimbers of its parts,
//! and the nimber of a component is the minimum excludant (mex) of the nimbers
//! of its options. [`Evaluator`] combines two memoised searches that share one
//! cache and all worker threads:
//!
//! * a lazy search decides questions like "is the nimber zero?" (or any other
//!   value). It needs one witness option wherever such an option exists, looks
//!   for cached witnesses before building options it may not need, and only
//!   examines all options of positions that really have the nimber in
//!   question. [`Evaluator::nimber`] asks it for 0, 1, 2, … in turn;
//! * an exhaustive search computes exact nimbers by mex over all options. The
//!   lazy search uses it for the smaller parts of sums.
//!
//! Both claim components in a sharded cache while working on them, so
//! workers rarely duplicate each other's work: a component another worker is
//! busy with is postponed until all other options have been examined, and only
//! computed a second time if it is still unfinished by then (workers never
//! block on each other, which keeps rayon's work stealing deadlock free).

mod cache;
pub mod kayles;
mod prove;

use std::{
    hash::Hash,
    ops::ControlFlow,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

use rayon::{ThreadPool, ThreadPoolBuilder, prelude::*};

use cache::{Cache, Probe, Set};
use prove::{Prover, Stop};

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
    /// Components expanded (including duplicates and symmetry shortcuts).
    pub expanded: usize,
    /// Expansions repeated because another worker was still busy with them.
    pub duplicated: usize,
    /// Components resolved by [`Component::is_zero_by_symmetry`].
    pub symmetric: usize,
    /// Large components searched without evaluating all their options.
    pub searched: usize,
}

/// Memoised, multi-threaded nimber computation for one component type.
pub struct Evaluator<C: Component> {
    cache: Cache<C::Key>,
    active: Set<C::Key>,
    /// The invariants of all components with a cached nimber.
    invariants: Set<u64>,
    pool: ThreadPool,
    parallel_depth: usize,
    expanded: AtomicUsize,
    duplicated: AtomicUsize,
    symmetric: AtomicUsize,
    searched: AtomicUsize,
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
            pool: build_pool(threads),
            parallel_depth: default_parallel_depth(threads),
            expanded: AtomicUsize::new(0),
            duplicated: AtomicUsize::new(0),
            symmetric: AtomicUsize::new(0),
            searched: AtomicUsize::new(0),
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

    /// How many levels of the search tree are expanded in parallel.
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
    pub fn try_has_nimber(
        &self,
        parts: &[C],
        target: usize,
        cancel: &AtomicBool,
    ) -> Result<bool, Cancelled> {
        let prover = Prover {
            search: Search { eval: self, cancel },
        };
        let stop = Stop {
            flag: cancel,
            parent: None,
        };
        self.pool.install(|| prover.sum(parts, target, &stop))
    }

    /// The nimber of the sum of `parts`.
    pub fn nimber(&self, parts: &[C]) -> usize {
        self.try_nimber(parts, &AtomicBool::new(false))
            .expect("not cancelled")
    }

    /// The nimber of the sum of `parts`, giving up once `cancel` is set.
    /// Everything finished before cancellation stays cached.
    pub fn try_nimber(&self, parts: &[C], cancel: &AtomicBool) -> Result<usize, Cancelled> {
        let prover = Prover {
            search: Search { eval: self, cancel },
        };
        let stop = Stop {
            flag: cancel,
            parent: None,
        };
        self.pool.install(|| {
            let mut target = 0;
            while !prover.sum(parts, target, &stop)? {
                target += 1;
            }
            Ok(target)
        })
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
        Stats {
            cached: self.cache.len(),
            expanded: self.expanded.load(Ordering::Relaxed),
            duplicated: self.duplicated.load(Ordering::Relaxed),
            symmetric: self.symmetric.load(Ordering::Relaxed),
            searched: self.searched.load(Ordering::Relaxed),
        }
    }

    /// Forgets all cached nimbers and resets the statistics.
    pub fn clear(&self) {
        self.cache.clear();
        self.invariants.clear();
        for counter in [
            &self.expanded,
            &self.duplicated,
            &self.symmetric,
            &self.searched,
        ] {
            counter.store(0, Ordering::Relaxed);
        }
    }

    /// The key of every cached component with its nimber, e.g. for
    /// persisting the cache.
    pub fn entries(&self) -> Vec<(C::Key, usize)> {
        self.cache.entries()
    }

    /// Records a known nimber, e.g. when restoring a persisted cache.
    pub fn insert(&self, key: C::Key, nimber: usize) {
        self.cache.publish(key, nimber);
    }
}

impl<C: Component> Evaluator<C> {
    fn publish(&self, component: &C, key: C::Key, nimber: usize) {
        self.cache.publish(key, nimber);
        if let Some(invariant) = component.invariant() {
            self.invariants.insert(invariant);
        }
    }
}

fn build_pool(threads: usize) -> ThreadPool {
    ThreadPoolBuilder::new()
        .num_threads(threads.max(1))
        .thread_name(|i| format!("impartial-{i}"))
        .build()
        .expect("failed to build the evaluator thread pool")
}

fn default_parallel_depth(threads: usize) -> usize {
    match threads {
        0 | 1 => 0,
        2..=16 => 2,
        _ => 3,
    }
}

struct Search<'a, C: Component> {
    eval: &'a Evaluator<C>,
    cancel: &'a AtomicBool,
}

impl<C: Component> Search<'_, C> {
    fn sum(&self, parts: &[C], depth: usize) -> Result<usize, Cancelled> {
        parts.iter().try_fold(0, |nimber, part| {
            Ok(nimber ^ self.force_component(part, depth)?)
        })
    }

    /// Like [`Self::sum`], but returns `None` instead of duplicating the work
    /// of another worker.
    fn try_sum(&self, parts: &[C], depth: usize) -> Result<Option<usize>, Cancelled> {
        let mut nimber = 0;
        for part in parts {
            match self.try_component(part, depth)? {
                Some(value) => nimber ^= value,
                None => return Ok(None),
            }
        }
        Ok(Some(nimber))
    }

    fn try_component(&self, component: &C, depth: usize) -> Result<Option<usize>, Cancelled> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(Cancelled);
        }
        if let Some(nimber) = component.known_nimber() {
            return Ok(Some(nimber));
        }
        let key = component.key();
        match self.eval.cache.claim(key) {
            Probe::Done(nimber) => Ok(Some(nimber)),
            Probe::Busy => Ok(None),
            Probe::Claimed => match self.expand(component, depth) {
                Ok(nimber) => {
                    self.eval.publish(component, key, nimber);
                    Ok(Some(nimber))
                }
                Err(cancelled) => {
                    self.eval.cache.release(&key);
                    Err(cancelled)
                }
            },
        }
    }

    fn force_component(&self, component: &C, depth: usize) -> Result<usize, Cancelled> {
        if let Some(nimber) = self.try_component(component, depth)? {
            return Ok(nimber);
        }
        self.eval.duplicated.fetch_add(1, Ordering::Relaxed);
        let nimber = self.expand(component, depth)?;
        self.eval.publish(component, component.key(), nimber);
        Ok(nimber)
    }

    fn expand(&self, component: &C, depth: usize) -> Result<usize, Cancelled> {
        self.eval.expanded.fetch_add(1, Ordering::Relaxed);
        if component.is_zero_by_symmetry() {
            self.eval.symmetric.fetch_add(1, Ordering::Relaxed);
            return Ok(0);
        }

        let options = component.options();
        let mut reachable = NimberSet::default();
        if depth < self.eval.parallel_depth && options.len() > 1 {
            let first: Vec<Option<usize>> = options
                .par_iter()
                .map(|option| self.try_sum(option, depth + 1))
                .collect::<Result<_, _>>()?;
            let deferred: Vec<&Vec<C>> = options
                .iter()
                .zip(&first)
                .filter_map(|(option, nimber)| match nimber {
                    Some(nimber) => {
                        reachable.insert(*nimber);
                        None
                    }
                    None => Some(option),
                })
                .collect();
            let second: Vec<usize> = deferred
                .into_par_iter()
                .map(|option| self.sum(option, depth + 1))
                .collect::<Result<_, _>>()?;
            second
                .into_iter()
                .for_each(|nimber| reachable.insert(nimber));
        } else {
            let mut deferred = Vec::new();
            for option in &options {
                match self.try_sum(option, depth + 1)? {
                    Some(nimber) => reachable.insert(nimber),
                    None => deferred.push(option),
                }
            }
            for option in deferred {
                reachable.insert(self.sum(option, depth + 1)?);
            }
        }
        Ok(reachable.mex())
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

    fn mex(&self) -> usize {
        self.words
            .iter()
            .position(|&word| word != u64::MAX)
            .map_or(self.words.len() * 64, |i| {
                i * 64 + self.words[i].trailing_ones() as usize
            })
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
    fn mex() {
        let mut set = NimberSet::default();
        assert_eq!(set.mex(), 0);
        [0, 1, 2, 4].into_iter().for_each(|n| set.insert(n));
        assert_eq!(set.mex(), 3);
        (0..64).for_each(|n| set.insert(n));
        assert_eq!(set.mex(), 64);
    }
}
