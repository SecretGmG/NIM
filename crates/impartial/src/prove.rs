//! Lazy search: decides whether a component has a given nimber without
//! computing the nimbers of all its options.
//!
//! `nimber(G) == t` holds exactly when no option of `G` has nimber `t` and
//! every smaller value is the nimber of some option. Asking that question of
//! the options in turn only needs one witness wherever an option with a given
//! nimber exists, so a position that is not `t` is usually settled by the
//! first suitable option, often one that is already cached. Sums are reduced
//! to one question about their largest part: the nimbers of the other parts
//! are computed exactly (by the exhaustive, parallel [`Search`]) and folded
//! into the target.
//!
//! The search runs in parallel where all options must be examined anyway:
//! the first option is searched alone ("young brothers wait"), the rest in
//! parallel, abandoning the others as soon as one answers the question.
//! Components another worker is deciding are postponed until last, as in the
//! exhaustive search.

use std::{
    ops::ControlFlow,
    sync::atomic::{AtomicBool, Ordering},
};

use rayon::prelude::*;

use crate::{
    Cancelled, Component, NimberSet, Search,
    cache::{EXCLUDABLE, Known},
};

/// How many options are searched one at a time before the rest are searched
/// in parallel. The first options settle a position often enough that
/// searching their siblings at the same time would mostly be wasted.
const ELDEST: usize = 1;

pub(crate) struct Prover<'a, C: Component> {
    pub search: Search<'a, C>,
}

/// A chain of flags: a search stops when any of its callers no longer needs
/// it, or the whole computation was cancelled.
pub(crate) struct Stop<'a> {
    pub flag: &'a AtomicBool,
    pub parent: Option<&'a Stop<'a>>,
}

impl Stop<'_> {
    fn stopped(&self) -> bool {
        self.flag.load(Ordering::Relaxed) || self.parent.is_some_and(Stop::stopped)
    }
}

/// What examining the options of a component established.
enum Verdict {
    Nimber(usize),
    /// The nimber is not the target.
    Not,
}

impl<C: Component> Prover<'_, C> {
    /// Whether the sum of `parts` has nimber `target`.
    pub fn sum(&self, parts: &[C], target: usize, stop: &Stop) -> Result<bool, Cancelled> {
        Ok(self.try_sum(parts, target, stop, true)?.expect("forced"))
    }

    /// Like [`Self::sum`], but unless `force` is set returns `None` instead of
    /// deciding a component another worker is deciding.
    fn try_sum(
        &self,
        parts: &[C],
        mut target: usize,
        stop: &Stop,
        force: bool,
    ) -> Result<Option<bool>, Cancelled> {
        let mut open: Vec<&C> = Vec::new();
        for part in parts {
            match self.quick(part) {
                Some(nimber) => target ^= nimber,
                None => open.push(part),
            }
        }
        let Some(largest) = (0..open.len()).max_by_key(|&i| open[i].weight()) else {
            return Ok(Some(target == 0));
        };
        let largest = open.swap_remove(largest);
        let others: Vec<usize> = open
            .par_iter()
            .map(|part| self.search.force_component(part, 0))
            .collect::<Result<_, _>>()?;
        target = others
            .into_iter()
            .fold(target, |target, nimber| target ^ nimber);
        self.part(largest, target, stop, force)
    }

    /// The nimber of `part` if it is known without searching.
    fn quick(&self, part: &C) -> Option<usize> {
        part.known_nimber()
            .or_else(|| self.search.eval.cache.get(&part.key()))
    }

    /// The nimber of the sum of `parts` if it is known without searching.
    fn value(&self, parts: &[C]) -> Option<usize> {
        parts
            .iter()
            .try_fold(0, |nimber, part| Some(nimber ^ self.quick(part)?))
    }

    fn part(
        &self,
        part: &C,
        target: usize,
        stop: &Stop,
        force: bool,
    ) -> Result<Option<bool>, Cancelled> {
        if stop.stopped() {
            return Err(Cancelled);
        }
        let eval = self.search.eval;
        let key = part.key();
        match eval.cache.known(&key) {
            Known::Nimber(nimber) => return Ok(Some(nimber == target)),
            Known::Excluded(mask) if target < EXCLUDABLE && mask >> target & 1 == 1 => {
                return Ok(Some(false));
            }
            _ => {}
        }
        let entered = eval.active.insert(key);
        if !entered && !force {
            return Ok(None);
        }
        eval.searched.fetch_add(1, Ordering::Relaxed);
        let verdict = self.decide(part, target, stop);
        if entered {
            eval.active.remove(&key);
        }
        Ok(Some(match verdict? {
            Verdict::Nimber(nimber) => {
                eval.publish(part, key, nimber);
                nimber == target
            }
            Verdict::Not => {
                eval.cache.exclude(key, target);
                false
            }
        }))
    }

    fn decide(&self, part: &C, target: usize, stop: &Stop) -> Result<Verdict, Cancelled> {
        let eval = self.search.eval;
        // Most positions are settled by an option that is already cached.
        // Look at the options that may be cached first: the others need not
        // even be canonicalised.
        let mut hit = false;
        part.visit_options_where(
            &|invariant| eval.invariants.contains(&invariant),
            &mut |option| {
                if self.value(&option) == Some(target) {
                    hit = true;
                    return ControlFlow::Break(());
                }
                ControlFlow::Continue(())
            },
        );
        if hit {
            return Ok(Verdict::Not);
        }
        if part.is_zero_by_symmetry() {
            eval.symmetric.fetch_add(1, Ordering::Relaxed);
            return Ok(Verdict::Nimber(0));
        }

        let mut reachable = NimberSet::default();
        let mut open = Vec::new();
        part.visit_options(&mut |option| {
            match self.value(&option) {
                Some(nimber) if nimber == target => {
                    hit = true;
                    return ControlFlow::Break(());
                }
                Some(nimber) => reachable.insert(nimber),
                None => open.push(option),
            }
            ControlFlow::Continue(())
        });
        if hit {
            return Ok(Verdict::Not);
        }
        // Is an open option the target? Smallest first.
        open.sort_by_cached_key(|option| option.iter().map(C::weight).max());
        let eldest = open.len().min(ELDEST);
        for option in &open[..eldest] {
            if self.sum(option, target, stop)? {
                return Ok(Verdict::Not);
            }
        }
        if self.any(&open[eldest..], target, stop)? {
            return Ok(Verdict::Not);
        }
        // No option has the target, so the nimber is the smallest value that
        // no option has, if that is below the target.
        for value in 0..target {
            if !reachable.contains(value) && !self.any(&open, value, stop)? {
                return Ok(Verdict::Nimber(value));
            }
        }
        Ok(Verdict::Nimber(target))
    }

    /// Whether one of `options` has nimber `target`, searching them in
    /// parallel and abandoning the others once one is found.
    fn any(&self, options: &[Vec<C>], target: usize, stop: &Stop) -> Result<bool, Cancelled> {
        let found = AtomicBool::new(false);
        let child = Stop {
            flag: &found,
            parent: Some(stop),
        };
        let check = |result: Result<Option<bool>, Cancelled>| match result {
            Ok(Some(true)) => {
                found.store(true, Ordering::Relaxed);
                false
            }
            Ok(None) => true,
            // Abandoned or cancelled: decided below.
            Ok(Some(false)) | Err(_) => false,
        };
        // Postpone options another worker is deciding: by the time the others
        // are done, their answer is usually known.
        let busy: Vec<&Vec<C>> = options
            .par_iter()
            .filter(|option| check(self.try_sum(option, target, &child, false)))
            .collect();
        busy.par_iter().for_each(|option| {
            check(self.try_sum(option, target, &child, true));
        });
        if stop.stopped() {
            return Err(Cancelled);
        }
        Ok(found.load(Ordering::Relaxed))
    }
}
