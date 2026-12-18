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
//! [`trace`] watches the evaluator's own search ([`impartial::Watch`]) on a
//! small board and records every step as a tree of questions, the moves tried
//! for them and the questions those moves lead to, with every piece placed on
//! the board so the figure can draw it.
use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
};

use impartial::{Component, Instant, Watch};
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
// The search, step by step

/// What a step of a [`Trace`] is.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The whole board: "what is its nimber?" or "is it ∗0?".
    Board = "board",
    /// "Is g(P) = target?", or "what is g(P)?" when `target` is -1.
    Question = "question",
    /// "Does some move from the piece reach ∗target?"
    Reach = "reach",
    /// One move tried for a [`Kind::Reach`].
    Move = "move",
}

/// How a step was answered.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// By the steps below it (the board, a reach or move that was searched).
    Search = "search",
    /// A question about a single line: a heap, whose nimber is its size.
    Heap = "heap",
    /// A question: the cache held the nimber. A move: every piece it
    /// leaves was known, so nothing was asked.
    Cache = "cache",
    /// The value was ruled out for this piece by an earlier question.
    Excluded = "excluded",
    /// A question: the target is above the number of dots. A reach: no move
    /// can reach the number of dots itself.
    Bound = "bound",
    /// A question: the piece has a mirror strategy, so it is ∗0. A move: it
    /// leaves such a piece (beside pieces whose nimbers cancel).
    Mirror = "mirror",
    /// A question: a move reaches the target, so the answer is no.
    Witness = "witness",
    /// A question: no move reaches its nimber, and every smaller value is
    /// reached.
    Exhausted = "exhausted",
    /// A question: every value below the limit is reached (the number of
    /// dots, or the target, which no move can reach), so that is the nimber.
    Limit = "limit",
    /// A reach: a move whose result was already known reaches the value.
    Known = "known",
}

/// One step of a [`Trace`]: a node of the tree of questions.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug)]
pub struct TraceNode {
    pub kind: Kind,
    /// The node it is asked on behalf of, or -1 for the board.
    pub parent: i32,
    pub depth: u32,
    /// The step at which it is asked and at which it is answered (equal
    /// when it is answered at once).
    pub opened: u32,
    pub closed: u32,
    /// The dots of the piece (labels of the board): the piece asked about,
    /// or the piece a move is made in. All dots for the board.
    pub nodes: Vec<u32>,
    /// For a question: equal pieces share this number.
    pub piece: i32,
    /// The value asked about, or -1 ("what is the nimber?").
    pub target: i32,
    /// A nimber for questions without a target and for the board, else 1
    /// (yes) or 0 (no).
    pub answer: i32,
    pub how: How,
    /// For a question: the nimber, once it is known (also after a no), or -1.
    pub nimber: i32,
    /// For a question answered no: the values ruled out left only `nimber`.
    pub candidate: bool,
    /// For a question: its moves were listed (counted as expanded), at step
    /// `listed_at`.
    pub listed: bool,
    pub listed_at: i32,
    /// For a question: its moves were kept from an earlier question.
    pub kept: bool,
    /// For a move: the dots taken.
    pub take: Vec<u32>,
    /// For a move: the pieces it leaves, their dots one after another,
    /// `rest_sizes` dots each.
    pub rest: Vec<u32>,
    pub rest_sizes: Vec<u32>,
    /// For each piece left: "heap" (a line), "cache" (its nimber was
    /// known), "open" (it is asked about below) or "pair" (it cancels with
    /// an equal piece).
    pub rest_how: Vec<String>,
    /// For each piece left: its nimber if known, or -1.
    pub rest_value: Vec<i32>,
}

/// The steps of one search, as a tree in the order the nodes are asked.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug)]
pub struct Trace {
    pub nodes: Vec<TraceNode>,
    /// How many steps: every node opens at one, and closes at a later one
    /// unless it was answered at once.
    pub steps: u32,
    pub nimber: u32,
    /// Questions asked, and the evaluator's own counters for the run.
    pub questions: u32,
    pub searched: u32,
    pub expanded: u32,
    pub symmetric: u32,
}

/// Records the search the evaluator runs to find the nimber of `board` (or,
/// with `zero`, to decide whether it is ∗0), on one thread and from an empty
/// cache. Small boards only: the trace has a node per step.
#[wasm_bindgen]
pub fn trace(board: &Board, zero: bool) -> Trace {
    let evaluator = Evaluator::with_threads(1);
    let position = board.position();
    let parts = position.parts();
    let recorder = Recorder::new(&evaluator, position, &parts, zero);
    let nimber = if zero {
        usize::from(!evaluator.watch_has_nimber(&parts, 0, &recorder))
    } else {
        evaluator.watch_nimber(&parts, &recorder)
    };
    let mut state = recorder.state.into_inner().expect("not poisoned");
    state.nodes[0].answer = if zero {
        i32::from(nimber == 0)
    } else {
        nimber as i32
    };
    state.clock += 1;
    let root = &mut state.nodes[0];
    root.closed = state.clock;
    let stats = evaluator.stats();
    Trace {
        steps: state.clock + 1,
        questions: state
            .nodes
            .iter()
            .filter(|n| n.kind == Kind::Question)
            .count() as u32,
        nodes: state.nodes,
        nimber: nimber as u32,
        searched: stats.searched as u32,
        expanded: stats.expanded as u32,
        symmetric: stats.symmetric as u32,
    }
}

/// A piece left on the board where the search may ask about it.
struct Slot {
    key: Fingerprint,
    nodes: Nodes,
    heap: bool,
    used: bool,
}

/// What a move leaves: its slots, and how the figure shows each.
struct Placed {
    take: Nodes,
    slots: Vec<Slot>,
    how: Vec<&'static str>,
    values: Vec<i32>,
}

struct State {
    nodes: Vec<TraceNode>,
    /// The nodes still open, innermost last.
    stack: Vec<usize>,
    /// Per node: the part of a question, and the slots of a move or the
    /// board.
    parts: Vec<Option<Part>>,
    slots: Vec<Vec<Slot>>,
    clock: u32,
    pieces: HashMap<Fingerprint, i32>,
}

/// Watches the evaluator's search and builds the tree of a [`Trace`].
struct Recorder<'a> {
    evaluator: &'a Evaluator,
    board: &'a Position,
    state: Mutex<State>,
}

/// The key of a piece in its general normal form: the same piece can come
/// as a grid from one position and in the general form from another.
fn general(part: &Part) -> Fingerprint {
    weighted_parts(part.classes())[0].key()
}

/// The connected pieces of a position, as sets of dots.
fn components(position: &Position) -> Vec<Nodes> {
    let mut found: Vec<Nodes> = Vec::new();
    for &line in position.lines() {
        let mut joined = line;
        found.retain(|&c| {
            let touches = c & joined != 0;
            if touches {
                joined |= c;
            }
            !touches
        });
        found.push(joined);
    }
    found.sort_unstable_by_key(|&c| c.trailing_zeros());
    found
}

fn sorted_keys(parts: &[Part]) -> Vec<Fingerprint> {
    let mut keys: Vec<Fingerprint> = parts.iter().map(general).collect();
    keys.sort_unstable();
    keys
}

impl<'a> Recorder<'a> {
    fn new(evaluator: &'a Evaluator, board: &'a Position, parts: &[Part], zero: bool) -> Self {
        let recorder = Self {
            evaluator,
            board,
            state: Mutex::new(State {
                nodes: Vec::new(),
                stack: Vec::new(),
                parts: Vec::new(),
                slots: Vec::new(),
                clock: 0,
                pieces: HashMap::new(),
            }),
        };
        let placed = recorder.split(board, parts);
        let mut state = recorder.lock();
        let root = state.open(Kind::Board, board.nodes(), true);
        state.nodes[root].target = if zero { 0 } else { -1 };
        state.slots[root] = placed.slots;
        drop(state);
        recorder
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().expect("not poisoned")
    }

    /// The position of the board with only the dots `nodes` left.
    fn within(&self, nodes: Nodes) -> Position {
        self.board.play(self.board.nodes() & !nodes)
    }

    /// The pieces of `position`, matched with `parts` (its parts as the
    /// engine sees them: lines merged into one heap, equal pairs cancelled).
    fn split(&self, position: &Position, parts: &[Part]) -> Placed {
        let mut wanted: Vec<(Fingerprint, &Part)> = parts
            .iter()
            .filter(|p| p.known_nimber().is_none())
            .map(|p| (general(p), p))
            .collect();
        let mut placed = Placed {
            take: 0,
            slots: Vec::new(),
            how: Vec::new(),
            values: Vec::new(),
        };
        for nodes in components(position) {
            let alone = position.play(position.nodes() & !nodes);
            let part = &alone.parts()[0];
            let key = general(part);
            let (how, value) = if let Some(size) = part.known_nimber() {
                ("heap", size as i32)
            } else if let Some(i) = wanted.iter().position(|&(k, _)| k == key) {
                let (_, engine) = wanted.swap_remove(i);
                match self.evaluator.cached_nimber(std::slice::from_ref(engine)) {
                    Some(nimber) => ("cache", nimber as i32),
                    None => ("open", -1),
                }
            } else {
                ("pair", -1)
            };
            placed.slots.push(Slot {
                key,
                nodes,
                heap: part.known_nimber().is_some(),
                used: false,
            });
            placed.how.push(how);
            placed.values.push(value);
        }
        placed
    }

    /// The move from the piece on `nodes` that leaves `option`, and what it
    /// leaves.
    fn place(&self, nodes: Nodes, option: &[Part]) -> Option<Placed> {
        let position = self.within(nodes);
        let wanted = sorted_keys(option);
        position.moves().into_iter().find_map(|take| {
            let after = position.play(take);
            (sorted_keys(&after.parts()) == wanted).then(|| Placed {
                take,
                ..self.split(&after, option)
            })
        })
    }

    /// An option of `part` whose nimber is known to be `target`.
    fn known_option(&self, part: &Part, target: usize) -> Vec<Part> {
        part.options()
            .into_iter()
            .find(|option| self.evaluator.cached_nimber(option) == Some(target))
            .expect("an option has the value")
    }

    /// Adds a move node under the innermost open node, placed in the piece
    /// of the innermost open question.
    fn add_move(&self, state: &mut State, option: &[Part], how: How, tick: bool) -> usize {
        let question = state.question();
        let within = state.nodes[question]
            .nodes
            .iter()
            .fold(0 as Nodes, |s, &n| s | (1 as Nodes) << n);
        let placed = self
            .place(within, option)
            .expect("the move is found on the board");
        let target = state.nodes[*state.stack.last().expect("open")].target;
        let node = state.open(Kind::Move, within, tick);
        let n = &mut state.nodes[node];
        n.target = target;
        n.how = how;
        n.take = to_labels(placed.take);
        for slot in &placed.slots {
            n.rest.extend(to_labels(slot.nodes));
            n.rest_sizes.push(slot.nodes.count_ones());
        }
        n.rest_how = placed.how.iter().map(|s| s.to_string()).collect();
        n.rest_value = placed.values;
        state.slots[node] = placed.slots;
        node
    }

    /// A reach answered at once, with a move of known value reaching it.
    fn known_reach(&self, value: usize, option: &[Part]) {
        let mut state = self.lock();
        let reach = state.open(Kind::Reach, 0, true);
        state.nodes[reach].target = value as i32;
        state.nodes[reach].nodes = state.nodes[state.question()].nodes.clone();
        let mv = self.add_move(&mut state, option, How::Cache, false);
        state.nodes[mv].answer = 1;
        state.close(mv, 1, How::Cache);
        state.close(reach, 1, How::Known);
    }

    fn reach_note(&self, value: usize, answer: i32, how: How) {
        let mut state = self.lock();
        let reach = state.open(Kind::Reach, 0, true);
        state.nodes[reach].target = value as i32;
        state.nodes[reach].nodes = state.nodes[state.question()].nodes.clone();
        state.close(reach, answer, how);
    }
}

impl State {
    /// Opens a node under the innermost open one; with `tick`, at a step of
    /// its own.
    fn open(&mut self, kind: Kind, nodes: Nodes, tick: bool) -> usize {
        let parent = self.stack.last().copied();
        if tick && !self.nodes.is_empty() {
            self.clock += 1;
        }
        self.nodes.push(TraceNode {
            kind,
            parent: parent.map_or(-1, |p| p as i32),
            depth: parent.map_or(0, |p| self.nodes[p].depth + 1),
            opened: self.clock,
            closed: self.clock,
            nodes: to_labels(nodes),
            piece: -1,
            target: -1,
            answer: 0,
            how: How::Search,
            nimber: -1,
            candidate: false,
            listed: false,
            listed_at: -1,
            kept: false,
            take: Vec::new(),
            rest: Vec::new(),
            rest_sizes: Vec::new(),
            rest_how: Vec::new(),
            rest_value: Vec::new(),
        });
        self.parts.push(None);
        self.slots.push(Vec::new());
        let node = self.nodes.len() - 1;
        self.stack.push(node);
        node
    }

    /// Closes the innermost open node `node`: at a step of its own, unless
    /// nothing happened since it was opened.
    fn close(&mut self, node: usize, answer: i32, how: How) {
        assert_eq!(self.stack.pop(), Some(node), "steps nest");
        // Answered at once: no step of its own.
        if self.clock != self.nodes[node].opened {
            self.clock += 1;
        }
        let n = &mut self.nodes[node];
        n.answer = answer;
        n.how = how;
        n.closed = self.clock;
    }

    /// The innermost open question (or the board).
    fn question(&self) -> usize {
        *self
            .stack
            .iter()
            .rev()
            .find(|&&i| matches!(self.nodes[i].kind, Kind::Question | Kind::Board))
            .expect("a question is open")
    }

    fn top(&self) -> usize {
        *self.stack.last().expect("a node is open")
    }
}

impl Watch<Part> for Recorder<'_> {
    fn ask(&self, part: &Part, target: Option<usize>) {
        let mut state = self.lock();
        let parent = state.top();
        let key = general(part);
        // The piece on the board: a heap is all the lines left beside the
        // pieces, the other pieces are found by their form.
        let slots = &mut state.slots[parent];
        let nodes = if part.known_nimber().is_some() {
            slots.iter().filter(|s| s.heap).fold(0, |n, s| n | s.nodes)
        } else {
            let slot = slots
                .iter_mut()
                .find(|s| !s.used && !s.heap && s.key == key)
                .expect("the piece is on the board");
            slot.used = true;
            slot.nodes
        };
        let next = state.pieces.len() as i32;
        let piece = *state.pieces.entry(key).or_insert(next);
        let node = state.open(Kind::Question, nodes, true);
        state.nodes[node].piece = piece;
        state.nodes[node].target = target.map_or(-1, |t| t as i32);
        state.parts[node] = Some(part.clone());
    }

    fn instant(&self, answer: Instant) {
        let mut state = self.lock();
        let node = state.top();
        let target = state.nodes[node].target;
        let (how, nimber) = match answer {
            Instant::Known(n) => (How::Heap, Some(n)),
            Instant::Cached(n) => (How::Cache, Some(n)),
            Instant::Excluded => (How::Excluded, None),
            Instant::Bound => (How::Bound, None),
        };
        let nimber = nimber.map_or(-1, |n| n as i32);
        state.nodes[node].nimber = nimber;
        let answer = if target < 0 {
            nimber
        } else {
            i32::from(nimber == target)
        };
        state.close(node, answer, how);
    }

    fn searched(&self, nimber: Option<usize>) {
        let mut state = self.lock();
        let node = state.top();
        let target = state.nodes[node].target;
        let how = match nimber {
            _ if state.nodes[node].how == How::Mirror => How::Mirror,
            None => How::Witness,
            Some(n) => {
                let failed = state.nodes[node + 1..].iter().any(|c| {
                    c.parent == node as i32
                        && c.kind == Kind::Reach
                        && c.target == n as i32
                        && c.answer == 0
                        && c.how == How::Search
                });
                if failed { How::Exhausted } else { How::Limit }
            }
        };
        if let Some(n) = nimber {
            state.nodes[node].nimber = n as i32;
        }
        let answer = match nimber {
            Some(n) if target < 0 => n as i32,
            Some(n) => i32::from(n as i32 == target),
            None => 0,
        };
        state.close(node, answer, how);
    }

    fn mirror(&self) {
        let mut state = self.lock();
        let node = state.top();
        state.nodes[node].how = How::Mirror;
    }

    fn kept(&self) {
        let mut state = self.lock();
        let node = state.top();
        state.nodes[node].kept = true;
    }

    fn listed(&self) {
        let mut state = self.lock();
        let node = state.top();
        state.nodes[node].listed = true;
        state.nodes[node].listed_at = state.clock as i32;
    }

    fn witness(&self, option: Option<&[Part]>) {
        let (part, target) = {
            let state = self.lock();
            let node = state.top();
            let part = state.parts[node].clone().expect("a question");
            (part, state.nodes[node].target as usize)
        };
        let option = match option {
            Some(option) => option.to_vec(),
            None => self.known_option(&part, target),
        };
        self.known_reach(target, &option);
    }

    fn unreachable(&self, target: usize) {
        self.reach_note(target, 0, How::Bound);
    }

    fn skip(&self, value: usize, excluded: bool) {
        if excluded {
            self.reach_note(value, 1, How::Excluded);
        } else {
            let part = {
                let state = self.lock();
                state.parts[state.top()].clone().expect("a question")
            };
            self.known_reach(value, &self.known_option(&part, value));
        }
    }

    fn reach(&self, target: usize) {
        let mut state = self.lock();
        let question = state.question();
        let nodes = state.nodes[question].nodes.clone();
        let node = state.open(Kind::Reach, 0, true);
        state.nodes[node].target = target as i32;
        state.nodes[node].nodes = nodes;
    }

    fn reached(&self, found: bool) {
        let mut state = self.lock();
        let node = state.top();
        state.close(node, i32::from(found), How::Search);
    }

    fn certified(&self, option: &[Part]) {
        let mirror = option
            .iter()
            .any(|p| p.known_nimber().is_none() && p.is_zero_by_symmetry());
        let how = if mirror { How::Mirror } else { How::Cache };
        let mut state = self.lock();
        let node = self.add_move(&mut state, option, how, true);
        state.close(node, 1, how);
    }

    fn try_option(&self, option: &[Part]) {
        let mut state = self.lock();
        self.add_move(&mut state, option, How::Search, true);
    }

    fn tried(&self, found: Option<bool>) {
        let mut state = self.lock();
        let node = state.top();
        // A move whose pieces were all known needed no question.
        let quiet = state.clock == state.nodes[node].opened;
        let how = if quiet { How::Cache } else { How::Search };
        state.close(node, i32::from(found.expect("one thread")), how);
    }

    fn candidate(&self, nimber: usize) {
        let mut state = self.lock();
        let node = state.top();
        state.nodes[node].nimber = nimber as i32;
        state.nodes[node].candidate = true;
    }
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

    /// A watched run asks the same questions as an unwatched one: it ends
    /// with the same cache (every answer, as nimbers) and the same counters.
    #[test]
    fn watching_changes_nothing() {
        for (name, board) in boards() {
            for zero in [false, true] {
                let parts = board.position().parts();
                let plain = Evaluator::with_threads(1);
                let watched = Evaluator::with_threads(1);
                let recorder = Recorder::new(&watched, board.position(), &parts, zero);
                if zero {
                    assert_eq!(
                        plain.has_nimber(&parts, 0),
                        watched.watch_has_nimber(&parts, 0, &recorder),
                        "{name}"
                    );
                } else {
                    assert_eq!(
                        plain.nimber(&parts),
                        watched.watch_nimber(&parts, &recorder),
                        "{name}"
                    );
                }
                assert_eq!(plain.stats(), watched.stats(), "{name} {zero}");
                let mut a = plain.entries();
                let mut b = watched.entries();
                a.sort_unstable();
                b.sort_unstable();
                assert_eq!(a, b, "{name} {zero}");
            }
        }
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
                // The tree shows the same counts.
                let questions = |f: &dyn Fn(&TraceNode) -> bool| {
                    t.nodes
                        .iter()
                        .filter(|n| n.kind == Kind::Question && f(n))
                        .count() as u32
                };
                let instant = [How::Heap, How::Cache, How::Excluded, How::Bound];
                assert_eq!(
                    questions(&|n| !instant.contains(&n.how)),
                    t.searched,
                    "{name} {zero}"
                );
                assert_eq!(questions(&|n| n.listed), t.expanded, "{name} {zero}");
                assert_eq!(questions(&|_| true), t.questions, "{name} {zero}");
                if !zero {
                    assert_eq!(t.nimber, crate::solver::nimber(&board), "{name}");
                }
            }
        }
    }

    /// The boards of the figure, and the others above: the tree is well
    /// formed and every piece is drawn where it is on the board.
    #[test]
    fn trace_is_well_formed() {
        for (name, board) in boards() {
            for zero in [false, true] {
                let t = trace(&board, zero);
                let mut opened = vec![false; t.steps as usize];
                for (i, node) in t.nodes.iter().enumerate() {
                    assert!(
                        node.opened <= node.closed && node.closed < t.steps,
                        "{name}"
                    );
                    opened[node.opened as usize] = true;
                    if node.parent >= 0 {
                        let parent = &t.nodes[node.parent as usize];
                        assert!(node.parent < i as i32);
                        assert_eq!(node.depth, parent.depth + 1);
                        assert!(parent.opened <= node.opened && node.closed <= parent.closed);
                    }
                    match node.kind {
                        Kind::Question => {
                            let alone = keep_only(&board, node.nodes.clone()).unwrap();
                            let nimber = crate::solver::nimber(&alone) as i32;
                            if node.nimber >= 0 {
                                assert_eq!(node.nimber, nimber, "{name}");
                            }
                            if node.target < 0 {
                                assert_eq!(node.answer, nimber, "{name}");
                            } else {
                                assert_eq!(node.answer, i32::from(nimber == node.target));
                            }
                        }
                        Kind::Move => {
                            // The move is legal, and it leaves the pieces shown.
                            let piece = keep_only(&board, node.nodes.clone()).unwrap();
                            assert!(piece.is_move(node.take.clone()), "{name}");
                            let after = piece.play(node.take.clone()).unwrap();
                            let mut rest = node.rest.clone();
                            let mut left = after.nodes();
                            rest.sort_unstable();
                            left.sort_unstable();
                            assert_eq!(rest, left, "{name}");
                            let value = crate::solver::nimber(&after) as i32;
                            assert_eq!(node.answer, i32::from(value == node.target), "{name}");
                        }
                        _ => {}
                    }
                }
                // Every step opens something, except those that only close.
                assert!(opened[0]);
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
