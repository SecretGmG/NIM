//! Bindings for section 3: the search.
//!
//! Three ways to find a nimber, for figures that compare them:
//!
//! * [`naive_work`]: the definition run as it stands, on labelled positions
//!   (every play followed, or every position solved once);
//! * [`values_work`]: pieces solved once each, every option's exact value
//!   computed (the mex rule over the engine's own pieces and options);
//! * [`solver_work`]: the real evaluator, on a fresh cache.
//!
//! [`trace`] reruns the evaluator's search on a tiny board and records every
//! question it asks. It is a single-threaded copy of the steps of
//! `impartial::search`, built from the engine's own pieces
//! ([`Position::parts`], [`Part`]'s [`Component`] methods); its tests check
//! that it reaches the same nimbers with the same work as the real one.

use std::collections::{HashMap, HashSet};

use impartial::Component;
use taking_game::{Evaluator, Fingerprint, Nodes, Part, Position, nodes_iter, weighted_parts};
use wasm_bindgen::prelude::*;

use crate::board::{Board, to_labels};

// ---------------------------------------------------------------------------
// The definition as it stands

/// What following the definition costs on a labelled board.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NaiveWork {
    /// Positions visited when every play is followed to its end and nothing
    /// is remembered (the size of the game tree). A float: it grows fast.
    pub plays: f64,
    /// Different positions (sets of dots left) reachable from the board:
    /// the work when each position is solved once and remembered.
    pub positions: f64,
}

/// The cost of computing the nimber straight from its definition, with and
/// without remembering positions. Takes 2^dots steps: at most 20 dots.
#[wasm_bindgen(js_name = naiveWork)]
pub fn naive_work(board: &Board) -> NaiveWork {
    // Number the dots 0..n and walk all sets of dots left, smallest first:
    // a move only ever leads to a smaller set.
    let dots: Vec<usize> = nodes_iter(board.position().nodes()).collect();
    assert!(dots.len() <= 20, "too many dots to count every play");
    let dense = |nodes: Nodes| {
        dots.iter()
            .enumerate()
            .filter(|&(_, &d)| nodes >> d & 1 == 1)
            .fold(0usize, |set, (i, _)| set | 1 << i)
    };
    let lines: Vec<usize> = board.position().lines().iter().map(|&l| dense(l)).collect();
    let mut plays = vec![0u128; 1 << dots.len()];
    let mut reachable = vec![false; 1 << dots.len()];
    reachable[(1 << dots.len()) - 1] = true;
    for left in 0..plays.len() {
        // The game tree below `left`: itself, and the tree after each move.
        let mut size = 1;
        for (i, &line) in lines.iter().enumerate() {
            let on = line & left;
            // Every nonempty set of dots on this line, unless an earlier
            // line holds it too (then it was counted there).
            let mut take = on;
            while take != 0 {
                if lines[..i].iter().all(|&other| take & !other != 0) {
                    size += plays[left & !take];
                }
                take = (take - 1) & on;
            }
        }
        plays[left] = size;
    }
    // Which sets can be left: walk down from the full board.
    for left in (0..plays.len()).rev() {
        if !reachable[left] {
            continue;
        }
        for &line in &lines {
            let on = line & left;
            let mut take = on;
            while take != 0 {
                reachable[left & !take] = true;
                take = (take - 1) & on;
            }
        }
    }
    NaiveWork {
        plays: plays[plays.len() - 1] as f64,
        positions: reachable.iter().filter(|&&r| r).count() as f64,
    }
}

// ---------------------------------------------------------------------------
// Pieces, exact values

/// What solving piece by piece costs when every option's exact nimber is
/// computed.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValuesWork {
    pub nimber: u32,
    /// Pieces whose options were listed: each piece once, since all are
    /// remembered.
    pub expanded: u32,
}

/// Solves `board` piece by piece, remembering every piece, by computing the
/// exact nimber of every option (the mex rule, no questions).
#[wasm_bindgen(js_name = valuesWork)]
pub fn values_work(board: &Board) -> ValuesWork {
    let mut cache = HashMap::new();
    let mut expanded = 0;
    let nimber = board
        .position()
        .parts()
        .iter()
        .fold(0, |n, part| n ^ exact(part, &mut cache, &mut expanded));
    ValuesWork {
        nimber: nimber as u32,
        expanded,
    }
}

fn exact(part: &Part, cache: &mut HashMap<Fingerprint, usize>, expanded: &mut u32) -> usize {
    if let Some(nimber) = part.known_nimber() {
        return nimber;
    }
    let key = part.key();
    if let Some(&nimber) = cache.get(&key) {
        return nimber;
    }
    *expanded += 1;
    let mut reachable = HashSet::new();
    for option in part.options() {
        let value = option
            .iter()
            .fold(0, |n, piece| n ^ exact(piece, cache, expanded));
        reachable.insert(value);
    }
    let nimber = (0..)
        .find(|v| !reachable.contains(v))
        .expect("a free value");
    cache.insert(key, nimber);
    nimber
}

// ---------------------------------------------------------------------------
// The real solver

/// What the real evaluator needed, starting from an empty cache.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SolverWork {
    pub nimber: u32,
    /// Pieces whose options were listed (a piece listed again after its
    /// options were forgotten counts again).
    pub expanded: u32,
    /// Questions "is this piece ∗t?" or "what is this piece?" that needed a
    /// search: not answered by the cache or the bound.
    pub searched: u32,
    /// Pieces shown to be ∗0 by a mirror strategy.
    pub symmetric: u32,
    /// Pieces whose nimber ended up in the cache.
    pub cached: u32,
}

/// Solves `board` with a fresh evaluator (one thread, empty cache), so the
/// counts do not depend on what other figures solved first. With `zero`,
/// only asks whether the nimber is 0, as the bot does.
#[wasm_bindgen(js_name = solverWork)]
pub fn solver_work(board: &Board, zero: bool) -> SolverWork {
    let evaluator = Evaluator::with_threads(1);
    let parts = board.position().parts();
    let nimber = if zero {
        usize::from(!evaluator.has_nimber(&parts, 0))
    } else {
        evaluator.nimber(&parts)
    };
    let stats = evaluator.stats();
    SolverWork {
        nimber: nimber as u32,
        expanded: stats.expanded as u32,
        searched: stats.searched as u32,
        symmetric: stats.symmetric as u32,
        cached: stats.cached as u32,
    }
}

/// The same drawing with only the dots `nodes` left in play, for showing a
/// piece where it sits on the board.
#[wasm_bindgen(js_name = keepOnly)]
pub fn keep_only(board: &Board, nodes: Vec<u32>) -> Result<Board, JsError> {
    let keep = crate::board::to_nodes(&nodes)?;
    let position = board.position();
    Ok(board.with_position(position.play(position.nodes() & !keep)))
}

// ---------------------------------------------------------------------------
// The search, one question at a time

/// What a line of the trace asks.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// "What is the nimber of the board?" (or "Is the board ∗0?": `target`).
    Board = "board",
    /// "What is the nimber of this piece?"
    Value = "value",
    /// "Is this piece ∗target?"
    Is = "is",
    /// "Can a move from this piece reach ∗target?"
    Reach = "reach",
    /// "Does this move reach ∗target?": the option is `pieces` plus `heap`.
    Move = "move",
}

/// How a question was answered.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// A single line: a Nim heap, whose nimber is its size.
    Heap = "heap",
    /// The cache knew: the nimber, or that it is not the target.
    Cache = "cache",
    /// The target is above the bound (a piece of n dots is at most ∗n), or
    /// a move cannot reach the bound itself.
    Bound = "bound",
    /// A mirror strategy proves ∗0.
    Mirror = "mirror",
    /// A move to positions already solved reaches the target.
    Listed = "listed",
    /// Asked of the options, below.
    Search = "search",
    /// Ruled out earlier for this piece.
    Ruled = "ruled",
}

/// One question of a [`Trace`].
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug)]
pub struct TraceLine {
    pub ask: Ask,
    /// Nesting: 0 for the board, one more per question asked on its behalf.
    pub depth: u32,
    /// The piece asked about ([`Trace::pieces`] index), or -1.
    pub piece: i32,
    /// For [`Ask::Move`]: the pieces of the option still to be solved.
    pub pieces: Vec<u32>,
    /// For [`Ask::Move`]: the XOR of the option's parts already known.
    pub heap: u32,
    /// The value asked about, or -1 for [`Ask::Value`] and [`Ask::Board`].
    pub target: i32,
    /// The answer: a nimber for value questions, 1 (yes) or 0 (no) for the
    /// others.
    pub answer: u32,
    pub how: How,
    /// The piece's nimber if this question settled it on the way, or -1:
    /// "no, it is ∗2", or "only ∗3 is left".
    pub learned: i32,
    /// With `learned`: whether the bound and the values ruled out left a
    /// single candidate.
    pub candidate: bool,
    /// The step at which the question is asked and at which it is answered.
    pub opened: u32,
    pub closed: u32,
}

/// The questions of one search, in the order they were asked.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug)]
pub struct Trace {
    pub lines: Vec<TraceLine>,
    /// The dots of each piece on the traced board (labels), or empty if the
    /// piece is not a part of any position of that board as given.
    pub pieces: Vec<PieceInfo>,
    /// How many steps: every line opens and closes at a step.
    pub steps: u32,
    pub nimber: u32,
    /// The same counters as [`SolverWork`].
    pub expanded: u32,
    pub searched: u32,
    pub symmetric: u32,
}

/// A piece met in a [`Trace`].
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug)]
pub struct PieceInfo {
    /// Its dots, as labels of the traced board, if found there.
    pub nodes: Vec<u32>,
    /// Its lines over `0..dots`, for drawing it when `nodes` is empty.
    pub lines: Vec<String>,
    pub dots: u32,
    /// Its nimber.
    pub nimber: u32,
}

/// Records the questions the evaluator asks to find the nimber of `board`
/// (or, with `zero`, to decide whether it is ∗0), on one thread and from an
/// empty cache. Tiny boards only: the log has a line per question.
#[wasm_bindgen]
pub fn trace(board: &Board, zero: bool) -> Trace {
    let mut teacher = Teacher::default();
    let nimber = teacher.board(&board.position().parts(), zero);
    let pieces = teacher.pieces(board.position());
    Trace {
        steps: teacher.clock,
        lines: teacher.lines,
        pieces,
        nimber: nimber as u32,
        expanded: teacher.expanded,
        searched: teacher.searched,
        symmetric: teacher.symmetric,
    }
}

/// Values below this can be ruled out (as in the evaluator's cache).
const EXCLUDABLE: usize = 63;
/// Option lists longer than this are not kept (as in the evaluator).
const KEPT_OPTIONS: usize = 64;
/// Levels that look for a mirror strategy among all options first.
const LOOKAHEAD: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Known {
    Nimber(usize),
    Excluded(u64),
}

impl Known {
    fn is(self, value: usize) -> Option<bool> {
        match self {
            Known::Nimber(nimber) => Some(nimber == value),
            Known::Excluded(mask) => {
                (value < EXCLUDABLE && mask >> value & 1 == 1).then_some(false)
            }
        }
    }
}

/// The options of a piece: nimbers of those already known (a bit mask) and
/// the others, lightest first.
#[derive(Clone)]
struct Options {
    reachable: u64,
    open: Vec<Vec<Part>>,
}

fn bit(value: usize) -> u64 {
    if value < 64 { 1 << value } else { 0 }
}

/// The teaching search: the evaluator's steps with a log.
#[derive(Default)]
struct Teacher {
    cache: HashMap<Fingerprint, Known>,
    invariants: HashSet<u64>,
    kept: HashMap<Fingerprint, Options>,
    lines: Vec<TraceLine>,
    clock: u32,
    depth: u32,
    found: Vec<Part>,
    index: HashMap<Fingerprint, usize>,
    expanded: u32,
    searched: u32,
    symmetric: u32,
}

impl Teacher {
    // ---- the log ----

    fn piece(&mut self, part: &Part) -> i32 {
        let key = part.key();
        let next = self.found.len();
        let i = *self.index.entry(key).or_insert(next);
        if i == next {
            self.found.push(part.clone());
        }
        i as i32
    }

    /// Opens a line and nests what follows under it.
    fn open(&mut self, ask: Ask, piece: i32, target: Option<usize>) -> usize {
        self.lines.push(TraceLine {
            ask,
            depth: self.depth,
            piece,
            pieces: Vec::new(),
            heap: 0,
            target: target.map_or(-1, |t| t as i32),
            answer: 0,
            how: How::Search,
            learned: -1,
            candidate: false,
            opened: self.clock,
            closed: self.clock,
        });
        self.clock += 1;
        self.depth += 1;
        self.lines.len() - 1
    }

    fn close(&mut self, line: usize, answer: usize, how: How) {
        self.depth -= 1;
        let l = &mut self.lines[line];
        l.answer = answer as u32;
        l.how = how;
        // Answered at once: no separate step.
        if l.opened + 1 == self.clock && how != How::Search {
            l.closed = l.opened;
        } else {
            l.closed = self.clock;
            self.clock += 1;
        }
    }

    /// A question answered at once.
    fn note(&mut self, ask: Ask, piece: i32, target: Option<usize>, answer: usize, how: How) {
        let line = self.open(ask, piece, target);
        self.close(line, answer, how);
    }

    // ---- the cache ----

    fn quick(&self, part: &Part) -> Option<usize> {
        part.known_nimber()
            .or_else(|| match self.cache.get(&part.key()) {
                Some(&Known::Nimber(n)) => Some(n),
                _ => None,
            })
    }

    fn value(&self, parts: &[Part]) -> Option<usize> {
        parts
            .iter()
            .try_fold(0, |n, part| Some(n ^ self.quick(part)?))
    }

    fn publish(&mut self, part: &Part, nimber: usize) {
        self.cache.insert(part.key(), Known::Nimber(nimber));
        if let Some(invariant) = part.invariant() {
            self.invariants.insert(invariant);
        }
    }

    fn exclude(&mut self, key: Fingerprint, mask: u64) -> u64 {
        let mask = mask & ((1 << EXCLUDABLE) - 1);
        if mask == 0 {
            return 0;
        }
        match self.cache.entry(key).or_insert(Known::Excluded(0)) {
            Known::Nimber(_) => 0,
            Known::Excluded(old) => {
                *old |= mask;
                *old
            }
        }
    }

    // ---- the search (impartial::search, one thread) ----

    fn board(&mut self, parts: &[Part], zero: bool) -> usize {
        let line = self.open(Ask::Board, -1, zero.then_some(0));
        if zero {
            let is_zero = self.sum(parts, 0, 0);
            self.close(line, usize::from(is_zero), How::Search);
            usize::from(!is_zero)
        } else {
            let nimber = parts
                .iter()
                .fold(0, |n, part| n ^ self.part_nimber(part, 0));
            self.close(line, nimber, How::Search);
            nimber
        }
    }

    /// `Search::sum`: whether the sum of `parts` has nimber `target`.
    fn sum(&mut self, parts: &[Part], mut target: usize, depth: usize) -> bool {
        let mut open = Vec::new();
        for part in parts {
            if let Some(nimber) = part.known_nimber() {
                target ^= nimber;
                continue;
            }
            match self.cache.get(&part.key()) {
                Some(&Known::Nimber(nimber)) => target ^= nimber,
                _ => open.push(part),
            }
        }
        let Some(heaviest) = (0..open.len()).max_by_key(|&i| open[i].weight()) else {
            return target == 0;
        };
        let heaviest = open.swap_remove(heaviest);
        let mut others = 0;
        for part in open {
            others ^= self.part_nimber(part, depth);
        }
        self.part(heaviest, target ^ others, depth)
    }

    /// `Search::part_nimber`: the nimber of one piece.
    fn part_nimber(&mut self, part: &Part, depth: usize) -> usize {
        let piece = self.piece(part);
        if let Some(nimber) = part.known_nimber() {
            self.note(Ask::Value, piece, None, nimber, How::Heap);
            return nimber;
        }
        let excluded = match self.cache.get(&part.key()) {
            Some(&Known::Nimber(nimber)) => {
                self.note(Ask::Value, piece, None, nimber, How::Cache);
                return nimber;
            }
            Some(&Known::Excluded(mask)) => mask,
            None => 0,
        };
        let line = self.open(Ask::Value, piece, None);
        self.searched += 1;
        let (nimber, how) = self.mex(part, excluded, part.nimber_bound(), depth);
        self.publish(part, nimber);
        self.close(line, nimber, how);
        nimber
    }

    /// `Search::part`: whether one piece has nimber `target`.
    fn part(&mut self, part: &Part, target: usize, depth: usize) -> bool {
        let piece = self.piece(part);
        let key = part.key();
        let known = self.cache.get(&key).copied();
        if let Some(answer) = known.and_then(|k| k.is(target)) {
            self.note(
                Ask::Is,
                piece,
                Some(target),
                usize::from(answer),
                How::Cache,
            );
            return answer;
        }
        let excluded = match known {
            Some(Known::Excluded(mask)) => mask,
            _ => 0,
        };
        let bound = part.nimber_bound();
        if target > bound {
            self.note(Ask::Is, piece, Some(target), 0, How::Bound);
            return false;
        }
        let line = self.open(Ask::Is, piece, Some(target));
        self.searched += 1;
        let (verdict, how) = self.decide(part, key, target, excluded, bound, depth);
        let answer = match verdict {
            Ok(nimber) => {
                self.publish(part, nimber);
                if nimber != target {
                    self.lines[line].learned = nimber as i32;
                }
                nimber == target
            }
            Err(seen) => {
                let all = self.exclude(key, seen | bit(target));
                if let Some(nimber) = only_candidate(all, bound) {
                    self.publish(part, nimber);
                    self.lines[line].learned = nimber as i32;
                    self.lines[line].candidate = true;
                }
                false
            }
        };
        self.close(line, usize::from(answer), how);
        answer
    }

    /// `Search::mex`: the exact nimber of `part`, at most `bound` and not in
    /// `excluded`.
    fn mex(&mut self, part: &Part, excluded: u64, bound: usize, depth: usize) -> (usize, How) {
        let key = part.key();
        let options = match self.kept(key) {
            Some(options) => options,
            None => {
                if excluded & 1 == 0 && part.is_zero_by_symmetry() {
                    self.symmetric += 1;
                    return (0, How::Mirror);
                }
                let mut reachable = 0;
                let mut open = Vec::new();
                part.visit_options(&mut |option| {
                    match self.value(&option) {
                        Some(nimber) => reachable |= bit(nimber),
                        None => open.push(option),
                    }
                    std::ops::ControlFlow::Continue(())
                });
                self.expanded(reachable, open)
            }
        };
        let piece = self.piece(part);
        let nimber = self.lowest(piece, key, &options, excluded, bound, depth);
        (nimber, How::Search)
    }

    /// `Search::decide`: `Ok(nimber)` if the search settled the nimber,
    /// `Err(seen)` if it only showed the nimber is not `target`, nor any
    /// value in `seen`.
    fn decide(
        &mut self,
        part: &Part,
        key: Fingerprint,
        target: usize,
        excluded: u64,
        bound: usize,
        depth: usize,
    ) -> (Result<usize, u64>, How) {
        let piece = self.piece(part);
        let options = match self.kept(key) {
            Some(options) => options,
            None => {
                let mut reachable = 0u64;
                let mut hit = false;
                {
                    let (cache, invariants) = (&*self, &self.invariants);
                    part.visit_options_where(&|inv| invariants.contains(&inv), &mut |option| {
                        note(cache.value(&option), target, &mut reachable, &mut hit)
                    });
                }
                if hit {
                    self.note(Ask::Reach, piece, Some(target), 1, How::Listed);
                    return (Err(reachable), How::Listed);
                }
                if excluded & 1 == 0 && part.is_zero_by_symmetry() {
                    self.symmetric += 1;
                    return (Ok(0), How::Mirror);
                }
                let mut open = Vec::new();
                part.visit_options(&mut |option| {
                    let value = self.value(&option);
                    if value.is_none() {
                        open.push(option);
                    }
                    note(value, target, &mut reachable, &mut hit)
                });
                if hit {
                    self.note(Ask::Reach, piece, Some(target), 1, How::Listed);
                    return (Err(reachable), How::Listed);
                }
                self.expanded(reachable, open)
            }
        };
        let reached = if options.reachable & bit(target) != 0 {
            self.note(Ask::Reach, piece, Some(target), 1, How::Listed);
            true
        } else if target < bound {
            self.reach(piece, &options.open, target, depth + 1)
        } else {
            // No move from n dots reaches ∗n.
            self.note(Ask::Reach, piece, Some(target), 0, How::Bound);
            false
        };
        if reached {
            let seen = options.reachable;
            if options.open.len() <= KEPT_OPTIONS {
                self.kept.insert(key, options);
            }
            return (Err(seen), How::Search);
        }
        let nimber = self.lowest(piece, key, &options, excluded, target, depth);
        (Ok(nimber), How::Search)
    }

    fn expanded(&mut self, reachable: u64, mut open: Vec<Vec<Part>>) -> Options {
        self.expanded += 1;
        open.sort_by_cached_key(|option| option.iter().map(Part::weight).max());
        Options { reachable, open }
    }

    fn kept(&mut self, key: Fingerprint) -> Option<Options> {
        let Options {
            mut reachable,
            mut open,
        } = self.kept.remove(&key)?;
        open.retain(|option| match self.value(option) {
            Some(nimber) => {
                reachable |= bit(nimber);
                false
            }
            None => true,
        });
        Some(Options { reachable, open })
    }

    /// `Search::lowest`: the smallest value below `limit` no option has, or
    /// `limit`.
    fn lowest(
        &mut self,
        piece: i32,
        key: Fingerprint,
        options: &Options,
        excluded: u64,
        limit: usize,
        depth: usize,
    ) -> usize {
        for value in 0..limit {
            if options.reachable & bit(value) != 0 {
                self.note(Ask::Reach, piece, Some(value), 1, How::Listed);
                continue;
            }
            if Known::Excluded(excluded).is(value).is_some() {
                self.note(Ask::Reach, piece, Some(value), 1, How::Ruled);
                continue;
            }
            if !self.reach(piece, &options.open, value, depth + 1) {
                return value;
            }
            if value < EXCLUDABLE {
                self.exclude(key, 1 << value);
            }
        }
        limit
    }

    /// `Search::mirrored`: whether `option` is certified to be `target` by
    /// known nimbers and a mirror strategy for the one piece left.
    fn mirrored(&mut self, option: &[Part], mut target: usize) -> bool {
        let mut open = None;
        for part in option {
            if let Some(nimber) = part.known_nimber() {
                target ^= nimber;
                continue;
            }
            match self.cache.get(&part.key()) {
                Some(&Known::Nimber(nimber)) => target ^= nimber,
                Some(&Known::Excluded(mask)) if mask & 1 == 1 => return false,
                _ if open.is_some() => return false,
                _ => open = Some(part),
            }
        }
        target == 0
            && open.is_none_or(|part| {
                let mirror = part.is_zero_by_symmetry();
                if mirror {
                    self.symmetric += 1;
                    self.publish(part, 0);
                }
                mirror
            })
    }

    /// `Search::any`, logged as a "can a move reach ∗target?" question.
    fn reach(&mut self, piece: i32, options: &[Vec<Part>], target: usize, depth: usize) -> bool {
        let line = self.open(Ask::Reach, piece, Some(target));
        let found = self.any(options, target, depth);
        self.close(line, usize::from(found), How::Search);
        found
    }

    fn any(&mut self, options: &[Vec<Part>], target: usize, depth: usize) -> bool {
        if depth <= LOOKAHEAD {
            for option in options {
                if self.mirrored(option, target) {
                    let line = self.move_line(option, target);
                    self.close(line, 1, How::Mirror);
                    return true;
                }
            }
        }
        for option in options {
            let line = self.move_line(option, target);
            let quick = self.value(option).is_some();
            let found = self.sum(option, target, depth);
            self.close(
                line,
                usize::from(found),
                if quick { How::Cache } else { How::Search },
            );
            if found {
                return true;
            }
        }
        false
    }

    /// Opens a "does this move reach ∗target?" line.
    fn move_line(&mut self, option: &[Part], target: usize) -> usize {
        let mut heap = 0;
        let mut pieces = Vec::new();
        for part in option {
            match self.quick(part) {
                Some(n) if part.known_nimber().is_some() => heap ^= n,
                _ => pieces.push(self.piece(part) as u32),
            }
        }
        let line = self.open(Ask::Move, -1, Some(target));
        self.lines[line].pieces = pieces;
        self.lines[line].heap = heap as u32;
        line
    }

    // ---- drawing ----

    /// Every piece met, with its dots on `board` where some position of the
    /// board has it as its only part.
    fn pieces(&self, board: &Position) -> Vec<PieceInfo> {
        // Pieces are matched by their general normal form, since the same
        // piece may come as a grid from one position and in the general form
        // from another.
        let general = |part: &Part| weighted_parts(part.classes())[0].key();
        let wanted: HashMap<Fingerprint, usize> = self
            .found
            .iter()
            .enumerate()
            .map(|(i, part)| (general(part), i))
            .collect();
        let mut nodes: Vec<Option<Nodes>> = vec![None; self.found.len()];
        let all = board.nodes();
        let dots: Vec<usize> = nodes_iter(all).collect();
        let mut missing = self.found.len();
        let mut solved = HashMap::new();
        // Larger sets of dots first, so a piece is shown where the board is
        // still fullest.
        for subset in (1u64..1 << dots.len()).rev() {
            if missing == 0 {
                break;
            }
            let keep: Nodes = dots
                .iter()
                .enumerate()
                .filter(|&(i, _)| subset >> i & 1 == 1)
                .fold(0, |s, (_, &d)| s | 1 << d);
            let position = board.play(all & !keep);
            if position.nodes() != keep {
                continue;
            }
            if let [part] = &position.parts()[..]
                && let Some(&i) = wanted.get(&general(part))
                && nodes[i].is_none()
            {
                nodes[i] = Some(keep);
                missing -= 1;
            }
        }
        self.found
            .iter()
            .zip(nodes)
            .map(|(part, nodes)| PieceInfo {
                nodes: nodes.map(to_labels).unwrap_or_default(),
                lines: part
                    .lines()
                    .iter()
                    .map(|&l| {
                        nodes_iter(l)
                            .map(|n| n.to_string())
                            .collect::<Vec<_>>()
                            .join(",")
                    })
                    .collect(),
                dots: part.node_count() as u32,
                // The search may only have ruled values out: solve it.
                nimber: exact(part, &mut solved, &mut 0) as u32,
            })
            .collect()
    }
}

/// `Seen::note`: records an option's nimber; breaks once one is the target.
fn note(
    value: Option<usize>,
    target: usize,
    reachable: &mut u64,
    hit: &mut bool,
) -> std::ops::ControlFlow<()> {
    match value {
        Some(n) if n == target => {
            *hit = true;
            return std::ops::ControlFlow::Break(());
        }
        Some(n) => *reachable |= bit(n),
        None => {}
    }
    std::ops::ControlFlow::Continue(())
}

/// The single value at most `bound` that `excluded` leaves, if any.
fn only_candidate(excluded: u64, bound: usize) -> Option<usize> {
    if excluded == 0 || bound >= EXCLUDABLE {
        return None;
    }
    let candidates = !excluded & (u64::MAX >> (63 - bound));
    candidates
        .is_power_of_two()
        .then(|| candidates.trailing_zeros() as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boards() -> Vec<(&'static str, Board)> {
        let mut boards = vec![
            ("heaps 1 2 3", Board::heaps(vec![1, 2, 3]).unwrap()),
            ("heaps 2 2", Board::heaps(vec![2, 2]).unwrap()),
            ("kayles 7", Board::kayles(7).unwrap()),
            ("triangle 3", Board::triangle(3).unwrap()),
            ("triangle 4", Board::triangle(4).unwrap()),
        ];
        for (r, c) in [(2, 2), (2, 3), (2, 4), (3, 3), (2, 5), (3, 4), (4, 4)] {
            boards.push(("rect", Board::rect(r, c).unwrap()));
        }
        // A few positions part way through games.
        let rect = Board::rect(3, 4).unwrap();
        boards.push(("rect 3x4 - 0", rect.play(vec![0]).unwrap()));
        boards.push(("rect 3x4 - 0,3", rect.play(vec![0, 3]).unwrap()));
        let tri = Board::triangle(4).unwrap();
        boards.push(("triangle 4 - 0", tri.play(vec![0]).unwrap()));
        boards
    }

    #[test]
    fn trace_agrees_with_the_evaluator() {
        for (name, board) in boards() {
            for zero in [false, true] {
                let real = solver_work(&board, zero);
                let t = trace(&board, zero);
                assert_eq!(t.nimber, real.nimber, "{name} {zero}");
                assert_eq!(t.searched, real.searched, "{name} {zero}");
                assert_eq!(t.expanded, real.expanded, "{name} {zero}");
                assert_eq!(t.symmetric, real.symmetric, "{name} {zero}");
                if !zero {
                    assert_eq!(t.nimber, crate::solver::nimber(&board), "{name}");
                }
            }
        }
    }

    #[test]
    fn trace_is_well_formed() {
        // The boards of the stepper figure.
        for board in [
            Board::rect(2, 3).unwrap(),
            Board::triangle(3).unwrap(),
            Board::rect(3, 3).unwrap(),
        ] {
            for zero in [false, true] {
                let t = trace(&board, zero);
                assert!(!t.lines.is_empty());
                let mut seen = vec![0; t.steps as usize];
                for line in &t.lines {
                    assert!(line.opened <= line.closed && line.closed < t.steps);
                    seen[line.opened as usize] += 1;
                    if line.closed != line.opened {
                        seen[line.closed as usize] += 1;
                    }
                }
                // Every step opens or closes exactly one line.
                assert!(seen.iter().all(|&n| n == 1), "{seen:?}");
                // Every piece is found on the board, and its nimber is right.
                for piece in &t.pieces {
                    assert_eq!(piece.nodes.len() as u32, piece.dots);
                    let alone = keep_only(&board, piece.nodes.clone()).unwrap();
                    assert_eq!(crate::solver::nimber(&alone), piece.nimber);
                }
            }
        }
    }

    #[test]
    fn values_and_definition_agree() {
        for (name, board) in boards() {
            let values = values_work(&board);
            assert_eq!(values.nimber, crate::solver::nimber(&board), "{name}");
        }
        // Two heaps of one: plays {}, {0}, {1}, {0}{1}... by hand:
        // root, take 0 (then take 1), take 1 (then take 0) = 5 positions.
        let naive = naive_work(&Board::heaps(vec![1, 1]).unwrap());
        assert_eq!(naive.plays, 5.0);
        assert_eq!(naive.positions, 4.0);
        // A heap of two: root; take a, then b; take b, then a; take both.
        let naive = naive_work(&Board::heaps(vec![2]).unwrap());
        assert_eq!(naive.plays, 6.0);
        // Every set of dots of a grid can be left.
        assert_eq!(naive_work(&Board::rect(3, 3).unwrap()).positions, 512.0);
    }
}
