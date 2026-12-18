//! The search: decides whether a component has a given nimber without
//! computing the nimbers of all its options.
//!
//! `nimber(G) == t` holds exactly when no option of `G` has nimber `t` and
//! every smaller value is the nimber of some option. Asking that question of
//! the options in turn only needs one witness wherever an option with a given
//! nimber exists, so a position that is not `t` is usually settled by the
//! first suitable option, often one that is already cached. Exact nimbers are
//! found by asking for 0, 1, 2, … in turn; every answer is cached (as the
//! nimber or as a value the nimber is not), so later questions start where
//! earlier ones stopped. A sum is reduced to one question about its heaviest
//! part after computing the exact nimbers of the others.
//!
//! Searching is the last resort. A component may certify facts about its
//! nimber that need no search: the nimber itself, an upper bound
//! ([`Component::nimber_bound`]) or a mirror strategy
//! ([`Component::is_zero_by_symmetry`]). A bound rejects larger targets,
//! settles the nimber once every smaller value is reachable, and together
//! with the values already excluded may leave a single candidate. Near the
//! root, where every search below is large, all open options are checked for a
//! mirror strategy before any of them is searched.
//!
//! A component that was expanded but not decided is likely to be asked about
//! again, so its options are kept for a while (the most recent short lists,
//! in a table of fixed size) and need not be built a second time.
//!
//! Options are searched in parallel where all of them must be examined
//! anyway: the first open option is searched alone ("young brothers wait"),
//! the rest in parallel, abandoning the others as soon as one answers the
//! question. Components another worker is deciding are postponed until all
//! other options have been examined, and only decided a second time if they
//! are still undecided by then. Workers never block on each other, which keeps
//! rayon's work stealing deadlock free.

use std::{
    ops::ControlFlow,
    sync::atomic::{AtomicBool, Ordering},
};

use rayon::prelude::*;

use crate::{
    Cancelled, Component, Evaluator, NimberSet,
    cache::{Claim, EXCLUDABLE, Known, only_candidate},
};

/// How many open options are searched one at a time before the rest are
/// searched in parallel. The first options settle a position often enough
/// that searching their siblings at the same time would mostly be wasted.
const ELDEST: usize = 1;

/// Option lists with more open options than this are not kept. Short lists
/// belong to the small positions deep in the search, which are asked about
/// most often, and the limit bounds the memory the kept lists take.
const KEPT_OPTIONS: usize = 64;

/// How many levels below the root look for a mirror strategy in every open
/// option before searching any of them. One such option settles a question
/// that may otherwise take a long search, but checking all options of every
/// position costs more than it saves once the searches below are small.
const LOOKAHEAD: usize = 3;

/// A chain of flags: a search stops when any of its callers no longer needs
/// it, or the whole computation was cancelled (the root flag).
pub(crate) struct Stop<'a> {
    flag: &'a AtomicBool,
    parent: Option<&'a Stop<'a>>,
}

impl<'a> Stop<'a> {
    pub fn root(flag: &'a AtomicBool) -> Self {
        Self { flag, parent: None }
    }

    fn stopped(&self) -> bool {
        // Flags only ever go from false to true, and every search that saw a
        // flag set returns to its caller through a rayon join, which orders
        // that observation before the caller's own check.
        self.flag.load(Ordering::Relaxed) || self.parent.is_some_and(Stop::stopped)
    }

    fn check(&self) -> Result<(), Cancelled> {
        if self.stopped() {
            Err(Cancelled)
        } else {
            Ok(())
        }
    }
}

/// `Ok(None)` means another worker is deciding a component this answer
/// depends on, and the caller asked not to duplicate that work.
type Step<T> = Result<Option<T>, Cancelled>;

/// What examining the options of a component established.
enum Verdict {
    Nimber(usize),
    /// The nimber is not the target, nor any of the values below
    /// [`EXCLUDABLE`] whose bits are set (the nimbers of options seen on the
    /// way).
    Not(u64),
}

/// The options of a component: the nimbers of those whose nimber is known,
/// and the others, lightest first.
pub(crate) struct Options<C> {
    reachable: NimberSet,
    open: Vec<Vec<C>>,
}

/// The option nimbers seen while looking for one equal to the target.
struct Seen {
    target: usize,
    reachable: NimberSet,
    hit: bool,
}

impl Seen {
    fn note(&mut self, value: Option<usize>) -> ControlFlow<()> {
        match value {
            Some(nimber) if nimber == self.target => {
                self.hit = true;
                return ControlFlow::Break(());
            }
            Some(nimber) => self.reachable.insert(nimber),
            None => {}
        }
        ControlFlow::Continue(())
    }
}

/// An answer found without searching, reported by [`Watch::instant`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Instant {
    /// The component knows its own nimber ([`Component::known_nimber`]).
    Known(usize),
    /// The cache holds the nimber.
    Cached(usize),
    /// The cache holds that the nimber is not the target.
    Excluded,
    /// The target is above the bound ([`Component::nimber_bound`]).
    Bound,
}

/// Watches a search step by step (see [`Evaluator::watch_nimber`]). Every
/// method does nothing by default, and the unwatched search uses `()`, which
/// compiles to the search without any of these calls.
///
/// The steps nest. A question ([`ask`](Self::ask)) about a component ends
/// with [`instant`](Self::instant) or [`searched`](Self::searched); in
/// between, the search may list its options, ask whether some option has a
/// value ([`reach`](Self::reach) … [`reached`](Self::reached)), and that
/// tries options one by one ([`try_option`](Self::try_option) …
/// [`tried`](Self::tried)), each of which asks questions about its parts.
pub trait Watch<C>: Sync {
    /// Whether the watched search may examine options in parallel. A watcher
    /// that needs the steps in one definite order leaves this false, and the
    /// search then runs sequentially.
    const PARALLEL: bool = false;

    /// A question about `part`: whether its nimber is `target`, or (`None`)
    /// what its nimber is.
    fn ask(&self, _part: &C, _target: Option<usize>) {}
    /// The current question was answered without a search.
    fn instant(&self, _answer: Instant) {}
    /// The current question was answered by a search: the nimber it found,
    /// if any (a no may still settle the nimber, see
    /// [`candidate`](Self::candidate)).
    fn searched(&self, _nimber: Option<usize>) {}
    /// The component of the current question has a mirror strategy.
    fn mirror(&self) {}
    /// Its options were kept from an earlier question.
    fn kept(&self) {}
    /// One of its options was built, with its nimber if that is known.
    fn option(&self, _option: &[C], _nimber: Option<usize>) {}
    /// Its options are listed (the search counts it as expanded).
    fn listed(&self) {}
    /// An option with the target nimber was found among those whose nimber
    /// is known, so the answer is no; `None` if it is an option kept from an
    /// earlier question.
    fn witness(&self, _option: Option<&[C]>) {}
    /// No option can have the value `target`, the bound of the component.
    fn unreachable(&self, _target: usize) {}
    /// Looking for the nimber, `value` needs no search: an option has it
    /// (`excluded` false), or it was ruled out before.
    fn skip(&self, _value: usize, _excluded: bool) {}
    /// Whether some option has nimber `target` is searched.
    fn reach(&self, _target: usize) {}
    /// … and that search found one or not.
    fn reached(&self, _found: bool) {}
    /// An option is certified to have the target nimber without a search:
    /// its parts are known, except at most one with a mirror strategy.
    fn certified(&self, _option: &[C]) {}
    /// An option is searched for the target nimber.
    fn try_option(&self, _option: &[C]) {}
    /// … with this answer (`None`: postponed, another worker has it).
    fn tried(&self, _found: Option<bool>) {}
    /// After a no, the values ruled out leave only `nimber` up to the bound,
    /// which is therefore the nimber.
    fn candidate(&self, _nimber: usize) {}
}

impl<C> Watch<C> for () {
    const PARALLEL: bool = true;
}

impl<C, W: Watch<C>> Watch<C> for &W {
    const PARALLEL: bool = W::PARALLEL;
    fn ask(&self, part: &C, target: Option<usize>) {
        (**self).ask(part, target);
    }
    fn instant(&self, answer: Instant) {
        (**self).instant(answer);
    }
    fn searched(&self, nimber: Option<usize>) {
        (**self).searched(nimber);
    }
    fn mirror(&self) {
        (**self).mirror();
    }
    fn kept(&self) {
        (**self).kept();
    }
    fn option(&self, option: &[C], nimber: Option<usize>) {
        (**self).option(option, nimber);
    }
    fn listed(&self) {
        (**self).listed();
    }
    fn witness(&self, option: Option<&[C]>) {
        (**self).witness(option);
    }
    fn unreachable(&self, target: usize) {
        (**self).unreachable(target);
    }
    fn skip(&self, value: usize, excluded: bool) {
        (**self).skip(value, excluded);
    }
    fn reach(&self, target: usize) {
        (**self).reach(target);
    }
    fn reached(&self, found: bool) {
        (**self).reached(found);
    }
    fn certified(&self, option: &[C]) {
        (**self).certified(option);
    }
    fn try_option(&self, option: &[C]) {
        (**self).try_option(option);
    }
    fn tried(&self, found: Option<bool>) {
        (**self).tried(found);
    }
    fn candidate(&self, nimber: usize) {
        (**self).candidate(nimber);
    }
}

pub(crate) struct Search<'a, C: Component, W = ()> {
    pub eval: &'a Evaluator<C>,
    pub watch: W,
}

impl<C: Component, W: Watch<C>> Search<'_, C, W> {
    /// The nimber of `part` if it is known without searching.
    fn quick(&self, part: &C) -> Option<usize> {
        part.known_nimber()
            .or_else(|| self.eval.cache.get(&part.key()))
    }

    /// The nimber of the sum of `parts` if it is known without searching.
    fn value(&self, parts: &[C]) -> Option<usize> {
        parts
            .iter()
            .try_fold(0, |nimber, part| Some(nimber ^ self.quick(part)?))
    }

    fn parallel(&self, depth: usize, len: usize) -> bool {
        W::PARALLEL && depth < self.eval.parallel_depth && len > 1
    }

    /// The nimber of the sum of `parts`, computing the parts in parallel.
    pub fn nimber(&self, parts: &[C], stop: &Stop) -> Result<usize, Cancelled> {
        let nimber = |part: &C| {
            Ok(self
                .part_nimber(part, part.key(), stop, 0, true)?
                .expect("forced"))
        };
        if self.parallel(0, parts.len()) {
            parts
                .par_iter()
                .map(nimber)
                .try_reduce(|| 0, |a, b| Ok(a ^ b))
        } else {
            parts.iter().try_fold(0, |a, part| Ok(a ^ nimber(part)?))
        }
    }

    /// Whether the sum of `parts` has nimber `target`.
    pub fn has_nimber(&self, parts: &[C], target: usize, stop: &Stop) -> Result<bool, Cancelled> {
        Ok(self.sum(parts, target, stop, 0, true)?.expect("forced"))
    }

    /// Whether the sum of `parts` has nimber `target`. Unless `force` is set,
    /// gives up on components another worker is deciding.
    fn sum(
        &self,
        parts: &[C],
        mut target: usize,
        stop: &Stop,
        depth: usize,
        force: bool,
    ) -> Step<bool> {
        let mut open = Vec::new();
        for part in parts {
            if let Some(nimber) = part.known_nimber() {
                target ^= nimber;
                continue;
            }
            let key = part.key();
            match self.eval.cache.get(&key) {
                Some(nimber) => target ^= nimber,
                None => open.push((part, key)),
            }
        }
        // The heaviest part is decided lazily, the others exactly.
        let Some(heaviest) = (0..open.len()).max_by_key(|&i| open[i].0.weight()) else {
            return Ok(Some(target == 0));
        };
        let (heaviest, key) = open.swap_remove(heaviest);
        let others: Option<usize> = if self.parallel(depth, open.len()) {
            open.par_iter()
                .map(|&(part, key)| self.part_nimber(part, key, stop, depth, force))
                .try_reduce(|| Some(0), |a, b| Ok(a.zip(b).map(|(a, b)| a ^ b)))?
        } else {
            let mut nimber = 0;
            for &(part, key) in &open {
                match self.part_nimber(part, key, stop, depth, force)? {
                    Some(value) => nimber ^= value,
                    None => return Ok(None),
                }
            }
            Some(nimber)
        };
        match others {
            Some(others) => self.part(heaviest, key, target ^ others, stop, depth, force),
            None => Ok(None),
        }
    }

    /// The nimber of one component.
    fn part_nimber(
        &self,
        part: &C,
        key: C::Key,
        stop: &Stop,
        depth: usize,
        force: bool,
    ) -> Step<usize> {
        self.watch.ask(part, None);
        if let Some(nimber) = part.known_nimber() {
            self.watch.instant(Instant::Known(nimber));
            return Ok(Some(nimber));
        }
        stop.check()?;
        let excluded = match self.eval.cache.known(&key) {
            Some(Known::Nimber(nimber)) => {
                self.watch.instant(Instant::Cached(nimber));
                return Ok(Some(nimber));
            }
            Some(Known::Excluded(mask)) => mask,
            None => 0,
        };
        let Some(claim) = self.enter(key, force) else {
            return Ok(None);
        };
        let nimber = self.mex(part, key, excluded, part.nimber_bound(), stop, depth)?;
        drop(claim);
        self.eval.publish(part, key, nimber);
        self.watch.searched(Some(nimber));
        Ok(Some(nimber))
    }

    /// Whether one component has nimber `target`.
    fn part(
        &self,
        part: &C,
        key: C::Key,
        target: usize,
        stop: &Stop,
        depth: usize,
        force: bool,
    ) -> Step<bool> {
        self.watch.ask(part, Some(target));
        stop.check()?;
        let eval = self.eval;
        let known = eval.cache.known(&key);
        if let Some(answer) = known.and_then(|known| known.is(target)) {
            self.watch.instant(match known {
                Some(Known::Nimber(nimber)) => Instant::Cached(nimber),
                _ => Instant::Excluded,
            });
            return Ok(Some(answer));
        }
        let excluded = match known {
            Some(Known::Excluded(mask)) => mask,
            _ => 0,
        };
        let bound = part.nimber_bound();
        if target > bound {
            self.watch.instant(Instant::Bound);
            return Ok(Some(false));
        }
        let Some(claim) = self.enter(key, force) else {
            return Ok(None);
        };
        let verdict = self.decide(part, key, target, excluded, bound, stop, depth)?;
        drop(claim);
        Ok(Some(match verdict {
            Verdict::Nimber(nimber) => {
                eval.publish(part, key, nimber);
                self.watch.searched(Some(nimber));
                nimber == target
            }
            Verdict::Not(seen) => {
                let target = if target < EXCLUDABLE { 1 << target } else { 0 };
                let excluded = eval.cache.exclude(key, seen | target);
                // The values excluded so far may leave only one up to the
                // bound.
                if let Some(nimber) = only_candidate(excluded, bound) {
                    eval.publish(part, key, nimber);
                    self.watch.candidate(nimber);
                }
                self.watch.searched(None);
                false
            }
        }))
    }

    /// Starts searching `key`: `None` if another worker is searching it and
    /// `force` is not set, otherwise this worker's claim on it, if any.
    fn enter(&self, key: C::Key, force: bool) -> Option<Option<Claim<'_, C::Key>>> {
        let eval = self.eval;
        let claim = eval.active.claim(key);
        if claim.is_none() {
            if !force {
                return None;
            }
            eval.stats.duplicated.fetch_add(1, Ordering::Relaxed);
        }
        eval.stats.searched.fetch_add(1, Ordering::Relaxed);
        Some(claim)
    }

    /// The exact nimber of `part`, which is at most `bound` and not any value
    /// in `excluded`. Showing that no option has the nimber needs every
    /// option, so they are built once; values below it only need one witness
    /// each.
    fn mex(
        &self,
        part: &C,
        key: C::Key,
        excluded: u64,
        bound: usize,
        stop: &Stop,
        depth: usize,
    ) -> Result<usize, Cancelled> {
        let eval = self.eval;
        let options = match self.kept(key) {
            Some(options) => {
                self.watch.kept();
                options
            }
            None => {
                if excluded & 1 == 0 && part.is_zero_by_symmetry() {
                    eval.stats.symmetric.fetch_add(1, Ordering::Relaxed);
                    self.watch.mirror();
                    return Ok(0);
                }
                let mut reachable = NimberSet::default();
                let mut open = Vec::new();
                part.visit_options(&mut |option| {
                    let value = self.value(&option);
                    self.watch.option(&option, value);
                    match value {
                        Some(nimber) => reachable.insert(nimber),
                        None => open.push(option),
                    }
                    ControlFlow::Continue(())
                });
                self.expanded(reachable, open)
            }
        };
        self.lowest(key, &options, excluded, bound, stop, depth)
    }

    /// Whether `part` has nimber `target`, which it is not known not to have;
    /// its nimber is at most `bound`, which the target does not exceed, and
    /// not any value in `excluded`.
    #[allow(clippy::too_many_arguments)]
    fn decide(
        &self,
        part: &C,
        key: C::Key,
        target: usize,
        excluded: u64,
        bound: usize,
        stop: &Stop,
        depth: usize,
    ) -> Result<Verdict, Cancelled> {
        let eval = self.eval;
        let options = match self.kept(key) {
            Some(options) => {
                self.watch.kept();
                options
            }
            None => {
                // Every option nimber seen is a value the nimber is not.
                let mut seen = Seen {
                    target,
                    reachable: NimberSet::default(),
                    hit: false,
                };
                // Most positions are settled by an option that is already
                // cached. Look at the options that may be cached first: the
                // others need not even be built.
                part.visit_options_where(
                    &|invariant| eval.invariants.contains(&invariant),
                    &mut |option| self.witness(&option, seen.note(self.value(&option))),
                );
                if seen.hit {
                    return Ok(Verdict::Not(seen.reachable.low_bits()));
                }
                if excluded & 1 == 0 && part.is_zero_by_symmetry() {
                    eval.stats.symmetric.fetch_add(1, Ordering::Relaxed);
                    self.watch.mirror();
                    return Ok(Verdict::Nimber(0));
                }
                let mut open = Vec::new();
                part.visit_options(&mut |option| {
                    let value = self.value(&option);
                    self.watch.option(&option, value);
                    if value.is_none() {
                        open.push(option);
                    } else if value == Some(target) {
                        self.watch.witness(Some(&option));
                    }
                    seen.note(value)
                });
                if seen.hit {
                    return Ok(Verdict::Not(seen.reachable.low_bits()));
                }
                self.expanded(seen.reachable, open)
            }
        };
        // Is an option the target? The nimber is at most the bound, so a
        // target at the bound needs no proof that no option has it.
        if self.reachable(&options, target)
            || self.below(target, bound) && self.reach(&options.open, target, stop, depth + 1)?
        {
            // The position stays undecided: questions about other values
            // are likely to follow, so keep its options for them.
            let seen = options.reachable.low_bits();
            if options.open.len() <= KEPT_OPTIONS {
                eval.kept.put(key, options);
            }
            return Ok(Verdict::Not(seen));
        }
        // No option has the target, so the nimber is the smallest value that
        // no option has, if that is below the target.
        let nimber = self.lowest(key, &options, excluded, target, stop, depth)?;
        Ok(Verdict::Nimber(nimber))
    }

    /// Whether one of `options` has nimber `target`, searched as one step of
    /// the watched search.
    #[inline(always)]
    fn reach(
        &self,
        options: &[Vec<C>],
        target: usize,
        stop: &Stop,
        depth: usize,
    ) -> Result<bool, Cancelled> {
        self.watch.reach(target);
        let found = self.any(options, target, stop, depth)?;
        self.watch.reached(found);
        Ok(found)
    }

    /// Reports `option` as a witness if `flow` breaks (`Seen::note` found
    /// the target).
    #[inline(always)]
    fn witness(&self, option: &[C], flow: ControlFlow<()>) -> ControlFlow<()> {
        if flow.is_break() {
            self.watch.witness(Some(option));
        }
        flow
    }

    /// Whether an option of known nimber has nimber `target`.
    #[inline(always)]
    fn reachable(&self, options: &Options<C>, target: usize) -> bool {
        let reachable = options.reachable.contains(target);
        if reachable {
            self.watch.witness(None);
        }
        reachable
    }

    /// Whether an option can have nimber `target` below the bound: none can
    /// have the bound itself.
    #[inline(always)]
    fn below(&self, target: usize, bound: usize) -> bool {
        let below = target < bound;
        if !below {
            self.watch.unreachable(target);
        }
        below
    }

    /// The options of a component that was just expanded.
    fn expanded(&self, reachable: NimberSet, mut open: Vec<Vec<C>>) -> Options<C> {
        self.eval.stats.expanded.fetch_add(1, Ordering::Relaxed);
        self.watch.listed();
        open.sort_by_cached_key(|option| option.iter().map(C::weight).max());
        Options { reachable, open }
    }

    /// The options of a component kept by an earlier search that left it
    /// undecided, brought up to date with the cache.
    fn kept(&self, key: C::Key) -> Option<Options<C>> {
        let Options {
            mut reachable,
            mut open,
        } = self.eval.kept.take(&key)?;
        open.retain(|option| match self.value(option) {
            Some(nimber) => {
                reachable.insert(nimber);
                false
            }
            None => true,
        });
        Some(Options { reachable, open })
    }

    /// The smallest value below `limit` that no option has, or `limit` if
    /// every value below it is the nimber of an option.
    ///
    /// Values are tried in order, so all smaller ones are reachable by then:
    /// a value the nimber is known not to be (`excluded`) is reachable too.
    fn lowest(
        &self,
        key: C::Key,
        options: &Options<C>,
        excluded: u64,
        limit: usize,
        stop: &Stop,
        depth: usize,
    ) -> Result<usize, Cancelled> {
        for value in 0..limit {
            if options.reachable.contains(value) {
                self.watch.skip(value, false);
                continue;
            }
            if Known::Excluded(excluded).is(value).is_some() {
                self.watch.skip(value, true);
                continue;
            }
            if !self.reach(&options.open, value, stop, depth + 1)? {
                return Ok(value);
            }
            // Keep what was learnt in case the search is cancelled.
            if value < EXCLUDABLE {
                self.eval.cache.exclude(key, 1 << value);
            }
        }
        Ok(limit)
    }

    /// Whether `option` is certified to have nimber `target` without a
    /// search: its parts with known nimbers add up to the target and the one
    /// that is left, if any, has a mirror strategy.
    fn mirrored(&self, option: &[C], mut target: usize) -> bool {
        let eval = self.eval;
        let mut open = None;
        for part in option {
            if let Some(nimber) = part.known_nimber() {
                target ^= nimber;
                continue;
            }
            let key = part.key();
            match eval.cache.known(&key) {
                Some(Known::Nimber(nimber)) => target ^= nimber,
                Some(Known::Excluded(mask)) if mask & 1 == 1 => return false,
                _ if open.is_some() => return false,
                _ => open = Some((part, key)),
            }
        }
        let certified = target == 0
            && open.is_none_or(|(part, key)| {
                let mirror = part.is_zero_by_symmetry();
                if mirror {
                    eval.stats.symmetric.fetch_add(1, Ordering::Relaxed);
                    eval.publish(part, key, 0);
                }
                mirror
            });
        if certified {
            self.watch.certified(option);
        }
        certified
    }

    /// Whether one of `options` has nimber `target`, stopping at the first.
    fn any(
        &self,
        options: &[Vec<C>],
        target: usize,
        stop: &Stop,
        depth: usize,
    ) -> Result<bool, Cancelled> {
        if depth <= LOOKAHEAD && options.iter().any(|option| self.mirrored(option, target)) {
            return Ok(true);
        }
        let eldest = options.len().min(ELDEST);
        for option in &options[..eldest] {
            self.watch.try_option(option);
            let found = self
                .sum(option, target, stop, depth, true)?
                .expect("forced");
            self.watch.tried(Some(found));
            if found {
                return Ok(true);
            }
        }
        let options = &options[eldest..];
        if self.parallel(depth, options.len()) {
            return self.par_any(options, target, stop, depth);
        }
        // Postpone options another worker is deciding: by the time the others
        // are done, their answer is usually known.
        let mut busy = Vec::new();
        for option in options {
            self.watch.try_option(option);
            let found = self.sum(option, target, stop, depth, false)?;
            self.watch.tried(found);
            match found {
                Some(true) => return Ok(true),
                Some(false) => {}
                None => busy.push(option),
            }
        }
        for option in busy {
            self.watch.try_option(option);
            let found = self
                .sum(option, target, stop, depth, true)?
                .expect("forced");
            self.watch.tried(Some(found));
            if found {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn par_any(
        &self,
        options: &[Vec<C>],
        target: usize,
        stop: &Stop,
        depth: usize,
    ) -> Result<bool, Cancelled> {
        let found = AtomicBool::new(false);
        let child = Stop {
            flag: &found,
            parent: Some(stop),
        };
        // Whether the option still needs to be searched with `force`.
        let check = |result: Step<bool>| match result {
            Ok(Some(true)) => {
                found.store(true, Ordering::Relaxed);
                false
            }
            Ok(None) => true,
            // Abandoned or cancelled: decided below.
            Ok(Some(false)) | Err(Cancelled) => false,
        };
        let busy: Vec<&Vec<C>> = options
            .par_iter()
            .filter(|option| check(self.sum(option, target, &child, depth, false)))
            .collect();
        busy.par_iter().for_each(|option| {
            check(self.sum(option, target, &child, depth, true));
        });
        stop.check()?;
        Ok(found.load(Ordering::Relaxed))
    }
}
