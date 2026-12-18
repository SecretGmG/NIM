//! How a position gets its normal form: twin classes, then the colour
//! refinement and the search tree of numberings of [`label`](crate::label).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::{
    Lines, Nodes, Part, Position, canon, grid,
    label::{self, Labeller},
    nodes_iter,
};

// ---------------------------------------------------------------------------
// Twins

/// A class of twin nodes: nodes on exactly the same lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Twins {
    /// The nodes of the class.
    pub nodes: Nodes,
    /// The lines through it, as indices into [`Position::lines`].
    pub lines: Lines,
}

/// The twin classes of a position, sorted by their lines, as
/// [`Position::parts`] forms them before labelling.
pub fn twins(position: &Position) -> Vec<Twins> {
    let lines = position.lines();
    canon::component_classes(lines)
        .into_iter()
        .map(|class| {
            let nodes = nodes_iter(position.nodes())
                .filter(|&node| through(lines, node) == class.lines)
                .fold(0, |nodes: Nodes, node| nodes | 1 << node);
            debug_assert_eq!(nodes.count_ones(), class.count);
            Twins {
                nodes,
                lines: class.lines,
            }
        })
        .collect()
}

/// The lines through `node`, as indices into `lines`.
fn through(lines: &[Nodes], node: usize) -> Lines {
    lines
        .iter()
        .enumerate()
        .filter(|&(_, &line)| line >> node & 1 == 1)
        .fold(0, |set, (i, _)| set | 1 << i)
}

/// The number of different sets of nodes a move could take: nonempty sets
/// that lie on one line. Lines of up to 20 nodes.
pub fn raw_move_count(position: &Position) -> usize {
    let mut takes = HashSet::new();
    for &line in position.lines() {
        let nodes: Vec<usize> = nodes_iter(line).collect();
        assert!(nodes.len() <= 20, "a line of {} nodes", nodes.len());
        for subset in 1..1u32 << nodes.len() {
            takes.insert(
                nodes_iter(Nodes::from(subset)).fold(0 as Nodes, |take, i| take | 1 << nodes[i]),
            );
        }
    }
    takes.len()
}

// ---------------------------------------------------------------------------
// Colour refinement

/// How a line or a class got its colour in one round: its old colour,
/// together with the colours of the classes on the line (or of the lines
/// through the class), counted with multiplicity.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Recipe {
    /// The colour before the round.
    pub old: u32,
    /// The colours it was combined with, sorted.
    pub with: Vec<u32>,
}

/// The colours after one step of refinement, numbered from 0. A colour that
/// splits keeps its number for one of its pieces; the others get new ones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Colouring {
    /// The colour of each twin class, in the order of [`twins`].
    pub classes: Vec<u32>,
    /// The colour of each line, in the order of [`Position::lines`].
    pub lines: Vec<u32>,
    /// How many groups of tied lines there are (lines of one colour form a
    /// group).
    pub cells: usize,
    /// How each class got its colour in this round, if the round recoloured
    /// the classes. A class takes its old colour and those its lines had
    /// before the round.
    pub class_recipes: Option<Vec<Recipe>>,
    /// How each line got its colour in this round, if this is a round. A
    /// line takes its old colour and the new colours of its classes.
    pub line_recipes: Option<Vec<Recipe>>,
}

/// A connected position set up for the engine's labeller, and colour
/// numbers kept steady from step to step.
struct Setup {
    m: usize,
    classes: Vec<canon::Class>,
    labeller: Labeller,
    class_ids: ColourIds,
    line_ids: ColourIds,
}

impl Setup {
    /// The labeller for a connected position with at least two lines, with
    /// the root coloured but not refined.
    fn new(position: &Position) -> Option<Self> {
        let lines = position.lines();
        let m = lines.len();
        if m < 2 || canon::labelled_components(lines.to_vec()).len() != 1 {
            return None;
        }
        let classes = canon::component_classes(lines);
        let mut labeller = Labeller::default();
        labeller.prepare(m, &classes);
        Some(Self {
            m,
            classes,
            labeller,
            class_ids: ColourIds::default(),
            line_ids: ColourIds::default(),
        })
    }

    fn frame(&self) -> &label::Frame {
        &self.labeller.frames[0]
    }

    /// The current colours, with the recipes of the round that led to them
    /// from `before`.
    fn colouring(&mut self, before: Option<&Colouring>, recoloured_classes: bool) -> Colouring {
        let frame = &self.labeller.frames[0];
        let classes = self.class_ids.renumber(&frame.classes);
        let lines = self.line_ids.renumber(&frame.lines);
        let engine_classes = &self.labeller.classes;
        let on = &self.labeller.on;
        let (class_recipes, line_recipes) = match before {
            None => (None, None),
            Some(before) => {
                let class_recipes = recoloured_classes.then(|| {
                    engine_classes
                        .iter()
                        .enumerate()
                        .map(|(c, class)| {
                            recipe(
                                before.classes[c],
                                nodes_iter(class.lines).map(|l| before.lines[l]),
                            )
                        })
                        .collect()
                });
                let line_recipes = on
                    .iter()
                    .enumerate()
                    .map(|(l, &on)| recipe(before.lines[l], nodes_iter(on).map(|c| classes[c])))
                    .collect();
                (class_recipes, Some(line_recipes))
            }
        };
        Colouring {
            classes,
            lines,
            cells: frame.cells(),
            class_recipes,
            line_recipes,
        }
    }

    /// Runs rounds of the engine's refinement until it stops, as
    /// `label::refine` does, and returns the colours after every round.
    /// The classes are recoloured in the first round only if
    /// `recolour_classes`.
    fn refine(&mut self, start: &Colouring, mut recolour_classes: bool) -> Vec<Colouring> {
        let mut rounds: Vec<Colouring> = Vec::new();
        loop {
            let labeller = &mut self.labeller;
            let done = label::refine_round(
                &labeller.classes,
                &labeller.on,
                &mut labeller.frames[0],
                recolour_classes,
            );
            let before = rounds.last().unwrap_or(start).clone();
            rounds.push(self.colouring(Some(&before), recolour_classes));
            recolour_classes = true;
            if done {
                return rounds;
            }
        }
    }

    /// The lines in partition order.
    fn order(&self) -> Vec<u8> {
        (0..self.m).map(|i| self.frame().line(i)).collect()
    }

    /// The cells of the partition with more than one line.
    fn ties(&self) -> Vec<Vec<usize>> {
        let order = self.order();
        let colours = &self.frame().lines;
        let mut ties: Vec<Vec<usize>> = Vec::new();
        for (i, &line) in order.iter().enumerate() {
            let line = line as usize;
            match ties.last_mut() {
                Some(cell) if i > 0 && colours[order[i - 1] as usize] == colours[line] => {
                    cell.push(line);
                }
                _ => ties.push(vec![line]),
            }
        }
        ties.retain(|cell| cell.len() > 1);
        ties
    }
}

fn recipe(old: u32, with: impl Iterator<Item = u32>) -> Recipe {
    let mut with: Vec<u32> = with.collect();
    with.sort_unstable();
    Recipe { old, with }
}

/// How the engine's colour refinement handles a connected position.
#[derive(Clone, Debug)]
pub struct Labelling {
    /// The twin classes, see [`twins`].
    pub twins: Vec<Twins>,
    /// The colours at the start and after every round of refinement, until
    /// a round splits nothing or every line has a colour of its own. At the
    /// start a class is coloured by its size and the number of its lines,
    /// and all lines alike.
    pub rounds: Vec<Colouring>,
    /// The engine's part, in the general form (never a grid).
    pub part: Part,
}

/// Reruns the colour refinement of a connected position with at least two
/// lines.
pub fn labelling(position: &Position) -> Option<Labelling> {
    let mut setup = Setup::new(position)?;
    let start = setup.colouring(None, false);
    // As in `label::refine` with uniform lines: the first round leaves the
    // classes alone.
    let mut rounds = setup.refine(&start, false);
    rounds.insert(0, start);
    Some(Labelling {
        twins: twins(position),
        rounds,
        part: label::canonical(setup.m, &setup.classes),
    })
}

// ---------------------------------------------------------------------------
// Choosing

/// One level of the search tree: a line chosen, given a colour of its own,
/// and refinement run again.
#[derive(Clone, Debug)]
pub struct Level {
    /// The line chosen on the way here; `None` at the root.
    pub chosen: Option<usize>,
    /// The colours after every round of refinement at this level.
    pub rounds: Vec<Colouring>,
}

impl Level {
    /// The stable colours this level ends with.
    pub fn stable(&self) -> &Colouring {
        self.rounds.last().expect("at least one round")
    }
}

/// A complete numbering of the lines and the write-up it gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Numbering {
    /// Line `order[i]` gets number `i`.
    pub order: Vec<usize>,
    /// The piece written down under this numbering, as the engine encodes
    /// it. Write-ups compare like the engine compares them.
    pub writeup: Vec<u64>,
    /// The same as a part (its fingerprint is the cache key if this
    /// write-up is the smallest).
    pub part: Part,
    /// Groups of lines that are still tied but swap with each other without
    /// changing the piece, so any order of them writes it down the same way.
    pub ties: Vec<Vec<usize>>,
}

/// A node of the engine's search tree, reached by choosing lines.
#[derive(Clone, Debug)]
pub struct Node {
    /// The twin classes, see [`twins`].
    pub twins: Vec<Twins>,
    /// The root, then one level per chosen line.
    pub levels: Vec<Level>,
    /// The group of tied lines the engine branches on here, in the order
    /// it tries them; `None` at the end of a path.
    pub branch: Option<Vec<usize>>,
    /// At the end of a path, the numbering it gives.
    pub end: Option<Numbering>,
}

/// Why a path cannot be followed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PathError {
    /// The position is not connected or has fewer than two lines.
    NotLabelled,
    /// The path ended before this choice.
    Ended(usize),
    /// Choice number `.0` is not in the group the engine branches on.
    NotInBranch(usize),
}

/// Follows the engine's search tree along `path`: refines the root as the
/// engine does, then for each line of `path` gives it a colour of its own
/// and refines again, as the engine does on the way down. Each line must
/// lie in the group the engine branches on at that node.
pub fn choose(position: &Position, path: &[usize]) -> Result<Node, PathError> {
    let mut setup = Setup::new(position).ok_or(PathError::NotLabelled)?;
    let m = setup.m;
    let start = setup.colouring(None, false);
    let mut root = setup.refine(&start, false);
    root.insert(0, start);
    let mut levels = vec![Level {
        chosen: None,
        rounds: root,
    }];
    let mut branch = branch(&setup, 0);
    for (depth, &line) in path.iter().enumerate() {
        let Some(cell) = &branch else {
            return Err(PathError::Ended(depth));
        };
        if !cell.contains(&line) {
            return Err(PathError::NotInBranch(depth));
        }
        setup.labeller.frames[0].individualise(line as u8);
        let individualised = setup.colouring(None, false);
        // The engine refines a child from its lines (`refine(.., true)`).
        let mut rounds = setup.refine(&individualised, true);
        rounds.insert(0, individualised);
        levels.push(Level {
            chosen: Some(line),
            rounds,
        });
        branch = self::branch(&setup, depth + 1);
    }
    let end = branch.is_none().then(|| {
        let order = setup.order();
        let labeller = &mut setup.labeller;
        labeller.leaf.order.clone_from(&order);
        labeller.encode();
        let writeup = labeller.leaf.encoded.clone();
        Numbering {
            order: order.iter().map(|&l| l as usize).collect(),
            part: Part::from_encoded(&writeup),
            writeup,
            ties: setup.ties(),
        }
    });
    debug_assert!(end.as_ref().is_none_or(|end| end.order.len() == m));
    Ok(Node {
        twins: twins(position),
        levels,
        branch,
        end,
    })
}

/// The group of lines the engine branches on at a node at `depth`, as in
/// `Labeller::node`: none once every line has a colour of its own (or the
/// depth bound is hit), else the smallest group of tied lines that do not
/// all swap with each other, if any.
fn branch(setup: &Setup, depth: usize) -> Option<Vec<usize>> {
    let frame = setup.frame();
    if frame.cells() == setup.m || depth >= setup.m {
        return None;
    }
    let order = setup.order();
    let (start, end) = setup.labeller.target(&order, frame.starts)?;
    Some(order[start..end].iter().map(|&l| l as usize).collect())
}

/// Every numbering of the whole search tree, without the shortcuts the
/// engine takes, in the order of a walk that tries the lines of each group
/// in the engine's order. Each comes with the path to it.
pub fn every_numbering(position: &Position) -> Option<Vec<(Vec<usize>, Numbering)>> {
    fn walk(position: &Position, path: &mut Vec<usize>, out: &mut Vec<(Vec<usize>, Numbering)>) {
        let node = choose(position, path).expect("a path of the tree");
        if let Some(end) = node.end {
            out.push((path.clone(), end));
            return;
        }
        for line in node.branch.expect("not an end") {
            path.push(line);
            walk(position, path, out);
            path.pop();
        }
    }
    Setup::new(position)?;
    let mut out = Vec::new();
    walk(position, &mut Vec::new(), &mut out);
    Some(out)
}

// ---------------------------------------------------------------------------
// The engine's own run

/// How a numbering the engine reached compared with those before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The first numbering.
    First,
    /// The same write-up as the first: a symmetry.
    LikeFirst,
    /// A smaller write-up than the best so far: the new best.
    Better,
    /// The same write-up as the best so far, which is not the first: a
    /// symmetry.
    LikeBest,
    /// A larger write-up than the best so far.
    Worse,
}

/// One thing the engine did during its search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// It reached a numbering along `path`.
    Numbering {
        path: Vec<usize>,
        order: Vec<usize>,
        writeup: Vec<u64>,
        verdict: Verdict,
        /// For an equal write-up, the symmetry it shows: line `l` of the
        /// earlier numbering goes to line `symmetry[l]`.
        symmetry: Option<Vec<usize>>,
        /// Branches skipped because that symmetry maps the first path onto
        /// this one: each the choices that lead to it.
        skipped: Vec<Vec<usize>>,
    },
    /// Two tied lines swap without changing the piece: a symmetry found
    /// without reaching a numbering.
    Swap { symmetry: Vec<usize> },
    /// After `path`, the engine did not try `line`: `symmetry`, built from
    /// symmetries found so far that keep every chosen line in place, takes
    /// it to `onto`, which was tried already.
    Skip {
        path: Vec<usize>,
        line: usize,
        onto: usize,
        symmetry: Vec<usize>,
    },
}

/// The engine's own search on a connected position.
#[derive(Clone, Debug)]
pub struct Run {
    /// What it did, in order.
    pub events: Vec<Event>,
    /// How many numberings it reached.
    pub leaves: usize,
    /// How many numberings the whole tree has.
    pub tree: usize,
    /// The smallest write-up, which it kept, and the same as a part.
    pub writeup: Vec<u64>,
    pub part: Part,
}

/// Collects what the engine reports while it searches.
#[derive(Default)]
struct Recorder {
    events: Vec<Event>,
    first: Vec<u8>,
    best: Vec<u8>,
    /// Numberings whose symmetry made the search jump back, with the depth
    /// it jumped to.
    jumps: Vec<(usize, usize)>,
}

fn lines_of(lines: &[u8]) -> Vec<usize> {
    lines.iter().map(|&l| l as usize).collect()
}

impl label::Watch for Recorder {
    fn leaf(&mut self, path: &[u8], leaf: &label::Leaf, outcome: label::Outcome) {
        let (verdict, reference) = match outcome {
            label::Outcome::First => {
                self.first.clone_from(&leaf.order);
                self.best.clone_from(&leaf.order);
                (Verdict::First, None)
            }
            label::Outcome::LikeFirst(jump) => {
                if let Some(depth) = jump {
                    self.jumps.push((self.events.len(), depth));
                }
                (Verdict::LikeFirst, Some(&self.first))
            }
            label::Outcome::Better => {
                self.best.clone_from(&leaf.order);
                (Verdict::Better, None)
            }
            label::Outcome::LikeBest => (Verdict::LikeBest, Some(&self.best)),
            label::Outcome::Worse => (Verdict::Worse, None),
        };
        let symmetry = reference.map(|from| lines_of(&label::mapping(from, &leaf.order)));
        self.events.push(Event::Numbering {
            path: lines_of(path),
            order: lines_of(&leaf.order),
            writeup: leaf.encoded.clone(),
            verdict,
            symmetry,
            skipped: Vec::new(),
        });
    }

    fn swap(&mut self, gamma: &[u8]) {
        self.events.push(Event::Swap {
            symmetry: lines_of(gamma),
        });
    }

    fn skip(&mut self, path: &[u8], line: u8, explored: &[u8], automorphisms: &[Vec<u8>]) {
        // The engine joins the orbits of all known symmetries that fix the
        // path; find one product of them that takes `line` to an explored
        // line.
        let fixing: Vec<&Vec<u8>> = automorphisms
            .iter()
            .filter(|gamma| path.iter().all(|&l| gamma[l as usize] == l))
            .collect();
        let m = automorphisms.first().map_or(0, Vec::len);
        let mut reached: Vec<Option<Vec<u8>>> = vec![None; m];
        reached[line as usize] = Some((0..m as u8).collect());
        let mut queue = std::collections::VecDeque::from([line]);
        let mut found = None;
        while let Some(at) = queue.pop_front() {
            if explored.contains(&at) {
                found = Some(at);
                break;
            }
            let so_far = reached[at as usize].clone().expect("reached");
            for gamma in &fixing {
                let next = gamma[at as usize];
                if reached[next as usize].is_none() {
                    reached[next as usize] =
                        Some(so_far.iter().map(|&l| gamma[l as usize]).collect());
                    queue.push_back(next);
                }
            }
        }
        let onto = found.expect("the engine skips only lines it can map to an explored one");
        self.events.push(Event::Skip {
            path: lines_of(path),
            line: line as usize,
            onto: onto as usize,
            symmetry: lines_of(reached[onto as usize].as_ref().expect("reached")),
        });
    }
}

/// Reruns the engine's search on a connected position with at least two
/// lines and records what it did.
pub fn engine_run(position: &Position) -> Option<Run> {
    let setup = Setup::new(position)?;
    let mut recorder = Recorder::default();
    let mut labeller = Labeller::default();
    labeller.search_watched(setup.m, &setup.classes, &mut recorder);
    // The branches a jump skipped: at every node of the path below the
    // depth jumped to, the lines of its group after the one chosen.
    for &(index, depth) in &recorder.jumps {
        let Event::Numbering { path, .. } = &recorder.events[index] else {
            unreachable!("a jump follows a numbering");
        };
        let mut skipped = Vec::new();
        for k in depth + 1..path.len() {
            let node = choose(position, &path[..k]).expect("a path the engine took");
            let group = node.branch.expect("a node inside the path");
            let at = group
                .iter()
                .position(|&l| l == path[k])
                .expect("chosen from the group");
            for &line in &group[at + 1..] {
                let mut branch = path[..k].to_vec();
                branch.push(line);
                skipped.push(branch);
            }
        }
        if let Event::Numbering { skipped: s, .. } = &mut recorder.events[index] {
            *s = skipped;
        }
    }
    Some(Run {
        events: recorder.events,
        leaves: labeller.leaves,
        tree: every_numbering(position)?.len(),
        writeup: labeller.best().encoded.clone(),
        part: Part::from_encoded(&labeller.best().encoded),
    })
}

/// Small colour numbers for hashed colours, kept steady from round to round.
#[derive(Default)]
struct ColourIds {
    ids: Vec<u32>,
    next: u32,
}

impl ColourIds {
    /// Numbers `hashes`, refining the previous numbering: within each old
    /// colour, the smallest hash keeps the number and larger ones get new
    /// numbers in increasing order of hash.
    fn renumber(&mut self, hashes: &[u64]) -> Vec<u32> {
        if self.ids.len() != hashes.len() {
            self.ids = vec![0; hashes.len()];
            self.next = 1;
        }
        let mut pieces: BTreeMap<u32, BTreeSet<u64>> = BTreeMap::new();
        for (&id, &hash) in self.ids.iter().zip(hashes) {
            pieces.entry(id).or_default().insert(hash);
        }
        let mut new_id: BTreeMap<(u32, u64), u32> = BTreeMap::new();
        for (id, hashes) in pieces {
            for (i, hash) in hashes.into_iter().enumerate() {
                let assigned = if i == 0 {
                    id
                } else {
                    self.next += 1;
                    self.next - 1
                };
                new_id.insert((id, hash), assigned);
            }
        }
        self.ids = self
            .ids
            .iter()
            .zip(hashes)
            .map(|(&id, &hash)| new_id[&(id, hash)])
            .collect();
        self.ids.clone()
    }
}

// ---------------------------------------------------------------------------
// Counting

/// How many forms the positions reachable from `start` take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormCount {
    /// Positions: every subset of the nodes of `start` taken.
    pub positions: usize,
    /// Different pieces with more than one line among them, as drawn: sets
    /// of lines over labelled nodes.
    pub pieces: usize,
    /// Different parts with more than one line, as the engine makes them:
    /// the keys the cache needs.
    pub parts: usize,
    /// Different games among those parts: their exact general forms.
    pub games: usize,
    /// Different normal forms of whole positions (lists of parts).
    pub forms: usize,
}

/// Counts the forms of every position reachable from `start` (at most 20
/// nodes).
pub fn count_forms(start: &Position) -> FormCount {
    let nodes: Vec<usize> = nodes_iter(start.nodes()).collect();
    assert!(nodes.len() <= 20, "{} nodes", nodes.len());
    let mut pieces = HashSet::new();
    let mut parts = HashSet::new();
    let mut games = HashSet::new();
    let mut forms = HashSet::new();
    for subset in 0..1u32 << nodes.len() {
        let take = nodes_iter(Nodes::from(subset)).fold(0 as Nodes, |take, i| take | 1 << nodes[i]);
        let position = start.play(take);
        for mut piece in canon::labelled_components(position.lines().to_vec()) {
            if piece.len() > 1 {
                piece.sort_unstable();
                pieces.insert(piece);
            }
        }
        let mut normal = position.parts();
        normal.sort_unstable();
        for part in normal.iter().filter(|part| part.heap_size().is_none()) {
            if parts.insert(part.fingerprint()) {
                let shape = part.shape();
                games.insert(label::canonical(shape.lines, &shape.classes));
            }
        }
        forms.insert(normal);
    }
    FormCount {
        positions: 1 << nodes.len(),
        pieces: pieces.len(),
        parts: parts.len(),
        games: games.len(),
        forms: forms.len(),
    }
}

/// The grid form of a part, if it is a grid that fits in 8×8.
pub fn grid_form(part: &Part) -> Option<u64> {
    part.as_grid().map(grid::Grid::matrix)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Builder, grid::Matrix};

    fn xorshift(mut state: u64) -> impl FnMut() -> u64 {
        move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        }
    }

    /// The position with every label `l` renamed to `perm[l]` and its lines
    /// shuffled.
    fn renamed(position: &Position, random: &mut impl FnMut() -> u64) -> Position {
        let mut perm: Vec<usize> = (0..128).collect();
        for i in (1..128).rev() {
            perm.swap(i, random() as usize % (i + 1));
        }
        let mut lines: Vec<Nodes> = position
            .lines()
            .iter()
            .map(|&l| nodes_iter(l).fold(0, |set, i| set | 1 << perm[i]))
            .collect();
        for i in (1..lines.len()).rev() {
            lines.swap(i, random() as usize % (i + 1));
        }
        Position::new(lines)
    }

    /// The boards of the section's figures.
    fn boards() -> Vec<Position> {
        let triangle = Builder::triangle(4).build();
        vec![
            Builder::triangle(3).build(),
            triangle.clone(),
            triangle.play(1 | 1 << 6),
            triangle.play(1 << 1 | 1 << 4),
            Builder::complete_graph(5).build(),
            Builder::rect(3, 4).build(),
            Position::from_lines([vec![0, 1, 2], vec![2, 3], vec![3, 4, 5], vec![1, 4]]),
            uneven(),
        ]
    }

    /// The uneven board of the choosing figure: a triangle of side 6
    /// without ten dots.
    fn uneven() -> Position {
        Builder::triangle(6)
            .build()
            .play(0b1000_0110_0100_0101_1111)
    }

    /// The boards of the choosing figure do what the text says: on the
    /// whole triangle every numbering writes the piece the same way, on the
    /// uneven board two numberings differ and the engine improves on its
    /// first.
    #[test]
    fn boards_of_the_choosing_figure() {
        let triangle = Builder::triangle(4).build();
        let all = every_numbering(&triangle).unwrap();
        assert!(all.len() > 1);
        assert!(all.iter().all(|(_, n)| n.writeup == all[0].1.writeup));

        let uneven = uneven();
        assert_eq!(uneven.nodes().count_ones(), 11);
        let all = every_numbering(&uneven).unwrap();
        let writeups: BTreeSet<_> = all.iter().map(|(_, n)| &n.writeup).collect();
        assert_eq!((all.len(), writeups.len()), (4, 2));
        let run = engine_run(&uneven).unwrap();
        assert!(run.events.iter().any(|e| matches!(
            e,
            Event::Numbering {
                verdict: Verdict::Better,
                ..
            }
        )));
        assert!(run.leaves < run.tree);
    }

    #[test]
    fn refinement_ends_in_the_engines_partition() {
        for position in boards() {
            let labelling = labelling(&position).expect("connected");
            assert_eq!(
                canon::parts(position.lines(), false),
                vec![labelling.part.clone()]
            );
            let classes = canon::component_classes(position.lines());
            let (lines, _, _) = label::stable_colours(position.lines().len(), &classes);
            let last = labelling.rounds.last().unwrap();
            // The same partition of the lines as the engine's stable colours.
            for i in 0..lines.len() {
                for j in 0..lines.len() {
                    assert_eq!(lines[i] == lines[j], last.lines[i] == last.lines[j]);
                }
            }
            assert_eq!(last.lines.iter().collect::<BTreeSet<_>>().len(), last.cells);
            let all = labelling.twins.iter().fold(0, |all, t| all | t.nodes);
            assert_eq!(all, position.nodes());
        }
        assert!(labelling(&Position::from_lines([vec![0, 1], vec![2, 3]])).is_none());
    }

    /// Colours only split, and two items get the same new colour exactly
    /// when their recipes agree.
    #[test]
    fn recipes_decide_colours() {
        for position in boards() {
            let labelling = labelling(&position).unwrap();
            assert!(labelling.rounds[0].line_recipes.is_none());
            assert!(labelling.rounds[1].class_recipes.is_none());
            for (r, pair) in labelling.rounds.windows(2).enumerate() {
                for colours in [
                    [&pair[0].lines, &pair[1].lines],
                    [&pair[0].classes, &pair[1].classes],
                ] {
                    let n = colours[0].len();
                    for (i, j) in (0..n).flat_map(|i| (0..n).map(move |j| (i, j))) {
                        if colours[0][i] != colours[0][j] {
                            assert_ne!(colours[1][i], colours[1][j]);
                        }
                    }
                }
                assert!(pair[1].cells >= pair[0].cells);
                let after = &pair[1];
                let mut checks = vec![(after.line_recipes.as_ref().unwrap(), &after.lines)];
                if r > 0 {
                    checks.push((after.class_recipes.as_ref().unwrap(), &after.classes));
                }
                for (recipes, colours) in checks {
                    for i in 0..recipes.len() {
                        for j in 0..recipes.len() {
                            assert_eq!(recipes[i] == recipes[j], colours[i] == colours[j]);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn twins_of_a_cross() {
        let position = Position::from_lines([vec![0, 1, 2], vec![2, 3, 4, 5]]);
        let twins = twins(&position);
        assert_eq!(twins.len(), 3);
        assert_eq!(raw_move_count(&position), 7 + 15 - 1);
        assert_eq!(position.moves().len(), (3 * 2 - 1) + (2 * 4 - 1) - 1);
    }

    /// Walking every path by hand reaches the engine's write-up as the
    /// smallest, and the engine's own run agrees with the walk.
    #[test]
    fn every_path_by_hand() {
        let mut random = xorshift(0x5eed_1234_abcd_ef01);
        for position in boards() {
            let all = every_numbering(&position).unwrap();
            let smallest = all.iter().map(|(_, n)| &n.writeup).min().unwrap();
            let engine = canon::parts(position.lines(), false);
            assert_eq!(vec![Part::from_encoded(smallest)], engine);
            let run = engine_run(&position).unwrap();
            assert_eq!(run.part, engine[0]);
            assert_eq!(run.tree, all.len());
            assert!(run.leaves <= run.tree);
            // Every numbering the engine reached is one of the walk's.
            for event in &run.events {
                match event {
                    Event::Numbering {
                        path,
                        order,
                        writeup,
                        ..
                    } => {
                        let found = all.iter().find(|(p, _)| p == path).expect("a path");
                        assert_eq!(&found.1.order, order);
                        assert_eq!(&found.1.writeup, writeup);
                    }
                    Event::Skip {
                        line,
                        onto,
                        symmetry,
                        path,
                    } => {
                        assert_eq!(symmetry[*line], *onto);
                        assert!(path.iter().all(|&l| symmetry[l] == l));
                    }
                    Event::Swap { .. } => {}
                }
            }
            // Equal write-ups differ by a symmetry: the map between the two
            // numberings keeps the piece.
            for (_, n) in &all {
                if n.writeup == *smallest {
                    let lines = position.lines();
                    let (_, best) = all.iter().find(|(_, b)| b.writeup == *smallest).unwrap();
                    let mut gamma = vec![0; lines.len()];
                    for (&a, &b) in best.order.iter().zip(&n.order) {
                        gamma[a] = b;
                    }
                    let classes = canon::component_classes(lines);
                    let image: BTreeSet<_> = classes
                        .iter()
                        .map(|c| {
                            let lines =
                                nodes_iter(c.lines).fold(0 as Lines, |s, l| s | 1 << gamma[l]);
                            (lines, c.count)
                        })
                        .collect();
                    let before: BTreeSet<_> = classes.iter().map(|c| (c.lines, c.count)).collect();
                    assert_eq!(image, before);
                }
            }
            // Renaming the dots changes neither the smallest write-up nor
            // the fingerprint.
            for _ in 0..5 {
                let other = renamed(&position, &mut random);
                let all = every_numbering(&other).unwrap();
                let min = all.iter().map(|(_, n)| &n.writeup).min().unwrap();
                assert_eq!(min, smallest);
                assert_eq!(
                    engine_run(&other).unwrap().part.fingerprint(),
                    engine[0].fingerprint()
                );
            }
        }
    }

    #[test]
    fn paths_must_follow_the_tree() {
        let triangle = Builder::triangle(4).build();
        let root = choose(&triangle, &[]).unwrap();
        let group = root.branch.clone().expect("the triangle has ties");
        let outside = (0..triangle.lines().len())
            .find(|l| !group.contains(l))
            .unwrap();
        assert_eq!(
            choose(&triangle, &[outside]).unwrap_err(),
            PathError::NotInBranch(0)
        );
        let node = choose(&triangle, &[group[0]]).unwrap();
        assert_eq!(node.levels.len(), 2);
        assert_eq!(node.levels[1].chosen, Some(group[0]));
        // The chosen line has a colour of its own.
        let stable = node.levels[1].stable();
        let colour = stable.lines[group[0]];
        assert_eq!(stable.lines.iter().filter(|&&c| c == colour).count(), 1);
    }

    /// A matrix from rows of `0`/`1` characters, column 0 first.
    fn matrix(rows: &[&str]) -> u64 {
        let mut m = 0u64;
        for (r, row) in rows.iter().enumerate() {
            let bits = row
                .chars()
                .enumerate()
                .filter(|&(_, ch)| ch == '1')
                .fold(0u16, |bits, (c, _)| bits | 1 << c);
            m.set_row(r, bits);
        }
        m
    }

    /// Every grid form of `matrix` over all orders of its rows and columns,
    /// with how many orders end in each.
    fn grid_forms(matrix: u64) -> BTreeMap<u64, usize> {
        let rows: Vec<usize> = (0..8).filter(|&r| matrix.row(r) != 0).collect();
        let used = (0..8).fold(0u16, |cols, r| cols | matrix.row(r));
        let cols: Vec<usize> = nodes_iter(Nodes::from(used)).collect();
        assert!(rows.len() <= 6 && cols.len() <= 6, "too large to permute");
        let mut forms = BTreeMap::new();
        for row_order in permutations(rows.len()) {
            for col_order in permutations(cols.len()) {
                let mut permuted = 0u64;
                for (r, &from_row) in row_order.iter().enumerate() {
                    let bits = matrix.row(rows[from_row]);
                    let row = col_order
                        .iter()
                        .enumerate()
                        .filter(|&(_, &from_col)| bits >> cols[from_col] & 1 == 1)
                        .fold(0u16, |row, (c, _)| row | 1 << c);
                    permuted.set_row(r, row);
                }
                let form = grid_form(&permuted.into_part()).expect("a grid");
                *forms.entry(form).or_insert(0) += 1;
            }
        }
        forms
    }

    /// All orders of `0..n`.
    fn permutations(n: usize) -> Vec<Vec<usize>> {
        let mut all = vec![Vec::new()];
        for k in 0..n {
            all = all
                .into_iter()
                .flat_map(|order: Vec<usize>| {
                    (0..=k).map(move |at| {
                        let mut order = order.clone();
                        order.insert(at, k);
                        order
                    })
                })
                .collect();
        }
        all
    }

    /// No grid of up to six nodes has more than one grid form; this one of
    /// seven has two, each reached from half of the orders of its rows and
    /// columns.
    #[test]
    fn smallest_grid_with_two_forms() {
        let two = matrix(&["010", "101", "101", "011"]);
        let forms = grid_forms(two);
        assert_eq!(forms.len(), 2);
        assert!(forms.values().all(|&count| count == 72));
        let games: BTreeSet<Part> = forms
            .keys()
            .map(|&form| {
                let shape = form.into_part().shape();
                label::canonical(shape.lines, &shape.classes)
            })
            .collect();
        assert_eq!(games.len(), 1);

        // Every connected grid of at most six nodes fits a 4×5 board (up to
        // transposing): its rows and columns are at most one more than its
        // nodes.
        let board = Builder::rect(4, 5).build();
        let mut grids = BTreeSet::new();
        for take in 0..1u32 << 20 {
            if take.count_ones() < 14 {
                continue;
            }
            for part in board.play(Nodes::from(take)).parts() {
                if let Some(form) = grid_form(&part) {
                    grids.insert(form);
                }
            }
        }
        assert!(grids.len() > 20, "{}", grids.len());
        for form in grids {
            assert_eq!(grid_forms(form).len(), 1, "{form:x}");
        }
    }
}
