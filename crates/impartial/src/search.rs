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
    cache::{Claim, EXCLUDABLE, Known},
};

/// How many open options are searched one at a time before the rest are
/// searched in parallel. The first options settle a position often enough
/// that searching their siblings at the same time would mostly be wasted.
const ELDEST: usize = 1;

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
    /// The nimber is not the target, nor any of these values (the nimbers
    /// of options seen on the way).
    Not(NimberSet),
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

pub(crate) struct Search<'a, C: Component> {
    pub eval: &'a Evaluator<C>,
}

impl<C: Component> Search<'_, C> {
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
        depth < self.eval.parallel_depth && len > 1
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
        if let Some(nimber) = part.known_nimber() {
            return Ok(Some(nimber));
        }
        stop.check()?;
        let excluded = match self.eval.cache.known(&key) {
            Some(Known::Nimber(nimber)) => return Ok(Some(nimber)),
            Some(Known::Excluded(mask)) => mask,
            None => 0,
        };
        let Some(claim) = self.enter(key, force) else {
            return Ok(None);
        };
        let nimber = self.mex(part, key, excluded, stop, depth)?;
        drop(claim);
        self.eval.publish(part, key, nimber);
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
        stop.check()?;
        let eval = self.eval;
        let known = eval.cache.known(&key);
        if let Some(answer) = known.and_then(|known| known.is(target)) {
            return Ok(Some(answer));
        }
        let excluded = match known {
            Some(Known::Excluded(mask)) => mask,
            _ => 0,
        };
        let Some(claim) = self.enter(key, force) else {
            return Ok(None);
        };
        let verdict = self.decide(part, key, target, excluded, stop, depth)?;
        drop(claim);
        Ok(Some(match verdict {
            Verdict::Nimber(nimber) => {
                eval.publish(part, key, nimber);
                nimber == target
            }
            Verdict::Not(mut excluded) => {
                excluded.insert(target);
                eval.cache.exclude(key, excluded.low_bits());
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

    /// The exact nimber of `part`, which is not any value in `excluded`.
    /// Showing that no option has the nimber needs every option, so they are
    /// built once; values below it only need one witness each.
    fn mex(
        &self,
        part: &C,
        key: C::Key,
        excluded: u64,
        stop: &Stop,
        depth: usize,
    ) -> Result<usize, Cancelled> {
        let eval = self.eval;
        if excluded & 1 == 0 && part.is_zero_by_symmetry() {
            eval.stats.symmetric.fetch_add(1, Ordering::Relaxed);
            return Ok(0);
        }
        let mut reachable = NimberSet::default();
        let mut open = Vec::new();
        part.visit_options(&mut |option| {
            match self.value(&option) {
                Some(nimber) => reachable.insert(nimber),
                None => open.push(option),
            }
            ControlFlow::Continue(())
        });
        eval.stats.expanded.fetch_add(1, Ordering::Relaxed);
        open.sort_by_cached_key(|option| option.iter().map(C::weight).max());
        for value in 0.. {
            if reachable.contains(value) || Known::Excluded(excluded).is(value).is_some() {
                continue;
            }
            if !self.any(&open, value, stop, depth + 1)? {
                return Ok(value);
            }
            // Keep what was learnt in case the search is cancelled.
            if value < EXCLUDABLE {
                eval.cache.exclude(key, 1 << value);
            }
        }
        unreachable!("a nimber is found before the values run out")
    }

    /// Whether `part` has nimber `target`, which it is not known not to have;
    /// nor is it any value in `excluded`.
    fn decide(
        &self,
        part: &C,
        key: C::Key,
        target: usize,
        excluded: u64,
        stop: &Stop,
        depth: usize,
    ) -> Result<Verdict, Cancelled> {
        let eval = self.eval;
        // Every option nimber seen is a value the nimber is not.
        let mut seen = Seen {
            target,
            reachable: NimberSet::default(),
            hit: false,
        };
        // Most positions are settled by an option that is already cached.
        // Look at the options that may be cached first: the others need not
        // even be built.
        part.visit_options_where(
            &|invariant| eval.invariants.contains(&invariant),
            &mut |option| seen.note(self.value(&option)),
        );
        if seen.hit {
            return Ok(Verdict::Not(seen.reachable));
        }
        if excluded & 1 == 0 && part.is_zero_by_symmetry() {
            eval.stats.symmetric.fetch_add(1, Ordering::Relaxed);
            return Ok(Verdict::Nimber(0));
        }

        let mut open = Vec::new();
        part.visit_options(&mut |option| {
            let value = self.value(&option);
            if value.is_none() {
                open.push(option);
            }
            seen.note(value)
        });
        if seen.hit {
            return Ok(Verdict::Not(seen.reachable));
        }
        eval.stats.expanded.fetch_add(1, Ordering::Relaxed);
        // Is an open option the target? Lightest first.
        open.sort_by_cached_key(|option| option.iter().map(C::weight).max());
        let reachable = seen.reachable;
        if self.any(&open, target, stop, depth + 1)? {
            return Ok(Verdict::Not(reachable));
        }
        // No option has the target, so the nimber is the smallest value that
        // no option has, if that is below the target. Values are tried in
        // order, so all smaller ones are reachable by then: a value the
        // nimber is known not to be is reachable too.
        for value in 0..target {
            if reachable.contains(value) || Known::Excluded(excluded).is(value).is_some() {
                continue;
            }
            if !self.any(&open, value, stop, depth + 1)? {
                return Ok(Verdict::Nimber(value));
            }
            if value < EXCLUDABLE {
                eval.cache.exclude(key, 1 << value);
            }
        }
        Ok(Verdict::Nimber(target))
    }

    /// Whether one of `options` has nimber `target`, stopping at the first.
    fn any(
        &self,
        options: &[Vec<C>],
        target: usize,
        stop: &Stop,
        depth: usize,
    ) -> Result<bool, Cancelled> {
        let eldest = options.len().min(ELDEST);
        for option in &options[..eldest] {
            if self
                .sum(option, target, stop, depth, true)?
                .expect("forced")
            {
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
            match self.sum(option, target, stop, depth, false)? {
                Some(true) => return Ok(true),
                Some(false) => {}
                None => busy.push(option),
            }
        }
        for option in busy {
            if self
                .sum(option, target, stop, depth, true)?
                .expect("forced")
            {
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
