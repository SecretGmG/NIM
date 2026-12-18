//! Canonical labelling of shapes by individualisation and refinement.
//!
//! The canonical form of a [`Shape`](crate::canon::Shape) orders its lines;
//! the classes then follow, sorted by the positions of their lines. The order
//! is found as in nauty. Colour refinement splits lines and classes by their
//! neighbourhoods; where it gets stuck, each line of the smallest tied cell is
//! individualised in turn, giving a search tree whose leaves order the lines
//! completely. The smallest encoding over all leaves is canonical, so
//! isomorphic shapes always get the same [`Part`].
//!
//! Automorphisms prune the tree: two leaves with equal encodings give one,
//! and swaps of two lines are checked directly, which finds most symmetries
//! of grid-like games without visiting a second leaf. The automorphisms found
//! also let move generation skip symmetric moves. Should the search exceed
//! its budget, the best leaf so far is used: still an exact relabelling, so
//! an overrun only costs cache hits, never correctness.

use std::cell::RefCell;

use crate::{Lines, MAX_LINES, Part, canon::Class, nodes_iter, part};

/// Leaves visited before settling for the best one so far.
const LEAF_BUDGET: usize = 256;

thread_local! {
    static LABELLER: RefCell<Labeller> = RefCell::new(Labeller::default());
}

/// The canonical part of connected twin classes with distinct lines over
/// lines `0..m`.
pub(crate) fn canonical(m: usize, classes: &[Class]) -> Part {
    if m == 1 {
        return Part::heap(classes.iter().map(|c| c.count).sum());
    }
    LABELLER.with_borrow_mut(|labeller| {
        labeller.search(m, classes);
        Part::from_encoded(&labeller.best().encoded)
    })
}

/// Automorphisms of connected twin classes with distinct lines over lines
/// `0..m`, as permutations of the lines. They generate a subgroup of the
/// automorphism group, usually all of it.
pub(crate) fn automorphisms(m: usize, classes: &[Class]) -> Vec<Vec<u8>> {
    if m == 1 {
        return Vec::new();
    }
    LABELLER.with_borrow_mut(|labeller| {
        labeller.search(m, classes);
        labeller.automorphisms.clone()
    })
}

/// Stable colours of the lines and classes of twin classes over lines
/// `0..m`, and the classes on each line.
pub(crate) fn stable_colours(m: usize, classes: &[Class]) -> (Vec<u64>, Vec<u64>, Vec<u128>) {
    let mut labeller = Labeller::default();
    labeller.load(m, classes);
    let root = labeller.frames.swap_remove(0);
    (root.lines, root.classes, labeller.on)
}

/// Colours of lines and classes at one node of the search tree, and the
/// ordered partition of the lines they induce. Equal structure gives equal
/// colours; hash collisions can only merge colour classes, never split them.
#[derive(Default)]
pub(crate) struct Frame {
    pub(crate) lines: Vec<u64>,
    pub(crate) classes: Vec<u64>,
    /// The lines in partition order, as the colour's high bits above the
    /// line. Cells keep their order as they split; within a cell, lines are
    /// sorted by colour.
    order: Vec<u64>,
    /// The positions in `order` where cells start.
    pub(crate) starts: u128,
    /// Mixed colours, scratch space for refinement.
    mixed: Vec<u64>,
}

/// Low bits of an `order` entry holding the line.
const LINE_BITS: u32 = 7;
const LINE_MASK: u64 = (1 << LINE_BITS) - 1;

impl Frame {
    /// The line at `position` of the partition order.
    pub(crate) fn line(&self, position: usize) -> u8 {
        (self.order[position] & LINE_MASK) as u8
    }

    pub(crate) fn cells(&self) -> usize {
        self.starts.count_ones() as usize
    }

    /// Splits `line` off its cell, to the front, and recolours it.
    pub(crate) fn individualise(&mut self, line: u8) {
        let position = self
            .order
            .iter()
            .position(|&entry| (entry & LINE_MASK) as u8 == line)
            .expect("every line is in the order");
        let start =
            (Lines::BITS - 1 - (self.starts & crate::first_lines(position + 1)).leading_zeros())
                as usize;
        self.order[start..=position].rotate_right(1);
        self.starts |= 1 << (start + 1);
        let key = &mut self.lines[line as usize];
        *key = mix(*key ^ 0x1d1d);
    }
}

/// The end of the cell starting at `start`, of `m` lines.
fn cell_end(starts: u128, start: usize, m: usize) -> usize {
    match starts.checked_shr(start as u32 + 1) {
        Some(rest) if rest != 0 => start + 1 + rest.trailing_zeros() as usize,
        _ => m,
    }
}

/// What happened to a leaf of the search, for a [`Watch`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// The first leaf.
    First,
    /// Encodes like the first leaf: an automorphism. If it maps the first
    /// path's branches onto this path down to the given depth, the search
    /// jumps back there.
    LikeFirst(Option<usize>),
    /// Smaller than the best leaf so far.
    Better,
    /// Encodes like the best leaf so far: an automorphism.
    LikeBest,
    /// Larger than the best leaf so far.
    Worse,
}

/// Watches the search of a [`Labeller`]. Every method does nothing by
/// default, and `()` watches nothing at no cost.
pub(crate) trait Watch {
    /// A complete order of the lines was reached along `path`.
    fn leaf(&mut self, _path: &[u8], _leaf: &Leaf, _outcome: Outcome) {}
    /// A swap of two lines was found to be an automorphism.
    fn swap(&mut self, _gamma: &[u8]) {}
    /// At the node after `path`, `line` was not explored: the automorphisms
    /// known so far that fix every line of `path` map it to a line of
    /// `explored`.
    fn skip(&mut self, _path: &[u8], _line: u8, _explored: &[u8], _automorphisms: &[Vec<u8>]) {}
}

impl Watch for () {}

/// A complete order of the lines and the encoding it gives.
#[derive(Default)]
pub(crate) struct Leaf {
    pub(crate) encoded: Vec<u64>,
    pub(crate) order: Vec<u8>,
}

/// Reusable state of the search, so that labelling allocates nothing.
#[derive(Default)]
pub(crate) struct Labeller {
    m: usize,
    /// The classes, sorted by lines, and the classes on each line.
    pub(crate) classes: Vec<Class>,
    pub(crate) on: Vec<u128>,
    width: usize,
    /// One frame per depth of the current path.
    pub(crate) frames: Vec<Frame>,
    /// Lines individualised on the way to the current node.
    path: Vec<u8>,
    /// The path to the first leaf, and that leaf.
    first_path: Vec<u8>,
    first: Leaf,
    /// The smallest leaf so far, unless that is the first.
    best: Leaf,
    best_is_first: bool,
    pub(crate) automorphisms: Vec<Vec<u8>>,
    pub(crate) leaves: usize,
    /// Scratch space for encoding a leaf.
    pub(crate) leaf: Leaf,
    packed: Vec<u128>,
    packed64: Vec<u64>,
    relabelled: Vec<Class>,
}

impl Labeller {
    /// Sets up the search for a shape and refines the root.
    fn load(&mut self, m: usize, classes: &[Class]) {
        self.prepare(m, classes);
        refine(&self.classes, &self.on, &mut self.frames[0], false);
    }

    /// Sets up the search for a shape, with the root coloured but not yet
    /// refined.
    pub(crate) fn prepare(&mut self, m: usize, classes: &[Class]) {
        self.m = m;
        self.classes.clear();
        self.classes.extend_from_slice(classes);
        self.classes.sort_unstable_by_key(|c| c.lines);
        self.width = part::width(classes.iter().map(|c| c.count).max().unwrap_or(1));
        self.on.clear();
        self.on.resize(m, 0);
        for (i, class) in self.classes.iter().enumerate() {
            nodes_iter(class.lines).for_each(|line| self.on[line] |= 1 << i);
        }
        if self.frames.is_empty() {
            self.frames.push(Frame::default());
        }
        // Classes start coloured by size and degree, lines uniformly.
        let root = &mut self.frames[0];
        root.lines.clear();
        root.lines.resize(m, 0);
        root.classes.clear();
        root.classes.extend(
            self.classes
                .iter()
                .map(|c| mix(u64::from(c.count) | u64::from(c.lines.count_ones()) << 32)),
        );
        root.order.clear();
        root.order.extend(0..m as u64);
        root.starts = 1;
    }

    pub(crate) fn search(&mut self, m: usize, classes: &[Class]) {
        self.search_watched(m, classes, &mut ());
    }

    /// [`Labeller::search`], reporting to `watch` on the way.
    pub(crate) fn search_watched(&mut self, m: usize, classes: &[Class], watch: &mut impl Watch) {
        self.load(m, classes);
        self.path.clear();
        self.first_path.clear();
        self.first.encoded.clear();
        self.best_is_first = true;
        self.automorphisms.clear();
        self.leaves = 0;
        self.node(0, true, watch);
    }

    /// Explores the subtree below the node at `depth` of the current path.
    /// Returns the depth to jump back to once an automorphism shows that the
    /// rest of the subtree repeats one already explored.
    ///
    /// A node is a leaf once every cell of tied lines is symmetric: when all
    /// lines of a cell swap with each other, every order of them encodes the
    /// same, so the order by label is as good as any. Whether a cell swaps
    /// does not depend on labels, so the tree stays label independent.
    fn node(&mut self, depth: usize, first: bool, watch: &mut impl Watch) -> Option<usize> {
        let m = self.m;
        let frame = &self.frames[depth];
        // Refinement splits off at least the individualised line, so the
        // depth bound only matters after a hash collision.
        if frame.cells() == m || depth >= m {
            return self.leaf(depth, watch);
        }
        let mut lines = [0u8; MAX_LINES];
        for (i, line) in lines[..m].iter_mut().enumerate() {
            *line = frame.line(i);
        }
        let starts = frame.starts;
        let Some((start, end)) = self.target(&lines[..m], starts) else {
            if first {
                // Record the swaps for move generation.
                let mut start = 0;
                while start < m {
                    let end = cell_end(starts, start, m);
                    self.find_swaps(&lines[start..end], watch);
                    start = end;
                }
            }
            return self.leaf(depth, watch);
        };
        let cell = &lines[start..end];
        if first {
            self.find_swaps(cell, watch);
        }

        let mut explored = [0u8; MAX_LINES];
        let mut explored_len = 0;
        for &line in cell {
            if self.leaves >= LEAF_BUDGET {
                break;
            }
            if first && self.equivalent(line, &explored[..explored_len], depth) {
                watch.skip(
                    &self.path,
                    line,
                    &explored[..explored_len],
                    &self.automorphisms,
                );
                continue;
            }
            let on_first_path = first && explored_len == 0;
            if self.frames.len() == depth + 1 {
                self.frames.push(Frame::default());
            }
            let (parents, children) = self.frames.split_at_mut(depth + 1);
            let (parent, child) = (&parents[depth], &mut children[0]);
            child.lines.clone_from(&parent.lines);
            child.classes.clone_from(&parent.classes);
            child.order.clone_from(&parent.order);
            child.starts = parent.starts;
            child.individualise(line);
            refine(&self.classes, &self.on, child, true);

            self.path.push(line);
            if on_first_path {
                self.first_path.push(line);
            }
            let jump = self.node(depth + 1, on_first_path, watch);
            self.path.pop();
            explored[explored_len] = line;
            explored_len += 1;
            if let Some(target) = jump
                && target < depth
            {
                return Some(target);
            }
        }
        None
    }

    /// The cell to branch on, given the lines in partition order and where
    /// cells start: the smallest cell whose lines do not all swap.
    #[inline]
    pub(crate) fn target(&self, lines: &[u8], starts: u128) -> Option<(usize, usize)> {
        let m = lines.len();
        let mut target: Option<(usize, usize)> = None;
        let mut start = 0;
        while start < m {
            let end = cell_end(starts, start, m);
            let cell = &lines[start..end];
            if cell.len() > 1
                && target.is_none_or(|(s, e)| cell.len() < e - s)
                && !cell[1..].iter().all(|&b| self.swaps(cell[0], b))
            {
                target = Some((start, end));
            }
            start = end;
        }
        target
    }

    /// Records every swap of `cell[0]` with another line of `cell` that is
    /// an automorphism. Such swaps fix all other lines, in particular the
    /// path so far, so they prune this node's children right away.
    fn find_swaps(&mut self, cell: &[u8], watch: &mut impl Watch) {
        for &b in cell.iter().skip(1) {
            if self.swaps(cell[0], b) {
                let mut gamma: Vec<u8> = (0..self.m as u8).collect();
                gamma.swap(cell[0] as usize, b as usize);
                watch.swap(&gamma);
                self.automorphisms.push(gamma);
            }
        }
    }

    /// Whether swapping lines `a` and `b` is an automorphism: every class on
    /// exactly one of them has a counterpart, equally large, on the other.
    fn swaps(&self, a: u8, b: u8) -> bool {
        let (a, b) = (a as usize, b as usize);
        nodes_iter(self.on[a] ^ self.on[b]).all(|i| {
            let class = self.classes[i];
            let image = class.lines ^ (1 << a | 1 << b);
            self.classes
                .binary_search_by_key(&image, |c| c.lines)
                .is_ok_and(|j| self.classes[j].count == class.count)
        })
    }

    /// Whether a known automorphism fixing the first path down to `depth`
    /// maps `line` to an explored sibling.
    fn equivalent(&self, line: u8, explored: &[u8], depth: usize) -> bool {
        if explored.is_empty() {
            return false;
        }
        let prefix = &self.first_path[..depth];
        let mut orbits = [0u8; MAX_LINES];
        let orbits = &mut orbits[..self.m];
        orbits
            .iter_mut()
            .enumerate()
            .for_each(|(i, o)| *o = i as u8);
        for gamma in &self.automorphisms {
            if prefix.iter().all(|&l| gamma[l as usize] == l) {
                for (from, &to) in gamma.iter().enumerate() {
                    union(orbits, from as u8, to);
                }
            }
        }
        let orbit = find(orbits, line);
        explored.iter().any(|&e| find(orbits, e) == orbit)
    }

    pub(crate) fn best(&self) -> &Leaf {
        if self.best_is_first {
            &self.first
        } else {
            &self.best
        }
    }

    fn leaf(&mut self, depth: usize, watch: &mut impl Watch) -> Option<usize> {
        self.leaves += 1;
        let frame = &self.frames[depth];
        self.leaf.order.clear();
        self.leaf.order.extend((0..self.m).map(|i| frame.line(i)));
        self.encode();
        if self.first.encoded.is_empty() {
            std::mem::swap(&mut self.first, &mut self.leaf);
            watch.leaf(&self.path, &self.first, Outcome::First);
            return None;
        }
        if self.leaf.encoded == self.first.encoded {
            let gamma = mapping(&self.first.order, &self.leaf.order);
            // The deepest common node of this path and the first path. If the
            // automorphism maps the first path's branch there onto ours, the
            // rest of our branch repeats the first one.
            let common = self
                .path
                .iter()
                .zip(&self.first_path)
                .take_while(|(a, b)| a == b)
                .count();
            let repeats = (0..=common).all(|i| gamma[self.first_path[i] as usize] == self.path[i]);
            self.automorphisms.push(gamma);
            let jump = repeats.then_some(common);
            watch.leaf(&self.path, &self.leaf, Outcome::LikeFirst(jump));
            return jump;
        }
        match self.leaf.encoded.cmp(&self.best().encoded) {
            std::cmp::Ordering::Less => {
                std::mem::swap(&mut self.best, &mut self.leaf);
                self.best_is_first = false;
                watch.leaf(&self.path, &self.best, Outcome::Better);
            }
            std::cmp::Ordering::Equal => {
                let gamma = mapping(&self.best().order, &self.leaf.order);
                self.automorphisms.push(gamma);
                watch.leaf(&self.path, &self.leaf, Outcome::LikeBest);
            }
            std::cmp::Ordering::Greater => watch.leaf(&self.path, &self.leaf, Outcome::Worse),
        }
        None
    }

    /// Encodes the shape with its lines in `self.leaf.order` into
    /// `self.leaf.encoded`.
    pub(crate) fn encode(&mut self) {
        let mut rank = [0u8; MAX_LINES];
        for (position, &line) in self.leaf.order.iter().enumerate() {
            rank[line as usize] = position as u8;
        }
        let classes = &self.classes;
        let relabel = |class: usize| {
            nodes_iter(classes[class].lines).fold(0 as Lines, |set, l| set | 1 << rank[l])
        };
        // Sorting lines and size packed into one integer is much cheaper
        // than sorting pairs.
        if self.m <= 32 {
            self.packed64.clear();
            self.packed64.extend(
                self.classes
                    .iter()
                    .enumerate()
                    .map(|(i, c)| (relabel(i) as u64) << 32 | u64::from(c.count)),
            );
            self.packed64.sort_unstable();
            let classes = self
                .packed64
                .iter()
                .map(|&p| (Lines::from(p >> 32), p as u32));
            part::encode(self.m, self.width, classes, &mut self.leaf.encoded);
        } else if self.m <= 96 {
            self.packed.clear();
            self.packed.extend(
                self.classes
                    .iter()
                    .enumerate()
                    .map(|(i, c)| relabel(i) << 32 | u128::from(c.count)),
            );
            self.packed.sort_unstable();
            let classes = self.packed.iter().map(|&p| (p >> 32, p as u32));
            part::encode(self.m, self.width, classes, &mut self.leaf.encoded);
        } else {
            self.relabelled.clear();
            self.relabelled
                .extend(self.classes.iter().enumerate().map(|(i, c)| Class {
                    lines: relabel(i),
                    count: c.count,
                }));
            self.relabelled.sort_unstable_by_key(|c| c.lines);
            let classes = self.relabelled.iter().map(|c| (c.lines, c.count));
            part::encode(self.m, self.width, classes, &mut self.leaf.encoded);
        }
    }
}

/// Refines a frame until its ordered partition of the lines is stable or
/// discrete. Unless `from_lines`, the lines are uniform and the classes
/// already coloured.
///
/// A round recolours the classes from their lines and then the lines from
/// their classes, and splits every cell by the new colours. Once a round
/// splits nothing, no later round would.
fn refine(classes: &[Class], on: &[u128], frame: &mut Frame, from_lines: bool) {
    // With uniform lines, the first recolouring of the classes adds nothing.
    let mut recolour_classes = from_lines;
    while !refine_round(classes, on, frame, recolour_classes) {
        recolour_classes = true;
    }
}

/// One round of [`refine`], recolouring the classes first only if
/// `recolour_classes`. Returns whether refinement is done: the round split
/// nothing, or every line is in a cell of its own.
#[inline]
pub(crate) fn refine_round(
    classes: &[Class],
    on: &[u128],
    frame: &mut Frame,
    recolour_classes: bool,
) -> bool {
    let m = on.len();
    let Frame {
        lines,
        classes: class_keys,
        order,
        starts,
        mixed,
    } = frame;
    if recolour_classes {
        mixed.clear();
        mixed.extend(lines.iter().map(|&key| mix(key)));
        for (key, class) in class_keys.iter_mut().zip(classes) {
            *key = nodes_iter(class.lines).fold(mix(*key ^ 0xc1a5), |acc, line| {
                acc.wrapping_add(mixed[line])
            });
        }
    }
    mixed.clear();
    mixed.extend(class_keys.iter().map(|&key| mix(key)));
    for (key, &on) in lines.iter_mut().zip(on) {
        *key = nodes_iter(on).fold(mix(*key ^ 0x11e5), |acc, class| {
            acc.wrapping_add(mixed[class])
        });
    }

    let cells = starts.count_ones();
    let mut start = 0;
    while start < m {
        let end = cell_end(*starts, start, m);
        if end - start > 1 {
            let cell = &mut order[start..end];
            for entry in cell.iter_mut() {
                let line = *entry & LINE_MASK;
                *entry = lines[line as usize] & !LINE_MASK | line;
            }
            cell.sort_unstable();
            for i in 1..cell.len() {
                if cell[i] >> LINE_BITS != cell[i - 1] >> LINE_BITS {
                    *starts |= 1 << (start + i);
                }
            }
        }
        start = end;
    }
    let refined = starts.count_ones();
    refined as usize == m || refined == cells
}

/// The permutation taking the line at each position of `from` to the line
/// at the same position of `to`.
pub(crate) fn mapping(from: &[u8], to: &[u8]) -> Vec<u8> {
    let mut gamma = vec![0u8; from.len()];
    for (&a, &b) in from.iter().zip(to) {
        gamma[a as usize] = b;
    }
    gamma
}

pub(crate) fn find(parents: &mut [u8], mut x: u8) -> u8 {
    while parents[x as usize] != x {
        let grandparent = parents[parents[x as usize] as usize];
        parents[x as usize] = grandparent;
        x = grandparent;
    }
    x
}

pub(crate) fn union(parents: &mut [u8], a: u8, b: u8) {
    let (a, b) = (find(parents, a), find(parents, b));
    parents[a.max(b) as usize] = a.min(b);
}

/// SplitMix64 finaliser.
pub(crate) fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Builder, Nodes, Position, canon, nodes_iter};

    /// A small random number generator for tests.
    fn xorshift(seed: u64) -> impl FnMut() -> u64 {
        let mut state = seed;
        move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        }
    }

    fn relabelled(position: &Position, random: &mut impl FnMut() -> u64) -> Position {
        let mut perm: Vec<usize> = (0..128).collect();
        for i in (1..128).rev() {
            perm.swap(i, random() as usize % (i + 1));
        }
        let mut lines: Vec<Nodes> = position
            .lines()
            .iter()
            .map(|&l| nodes_iter(l).fold(0, |m, i| m | 1 << perm[i]))
            .collect();
        for i in (1..lines.len()).rev() {
            lines.swap(i, random() as usize % (i + 1));
        }
        Position::new(lines)
    }

    /// Isomorphic positions get equal parts, whatever their labels. (Grids
    /// are only sorted, so this holds for the general form.)
    #[test]
    fn canonical_forms_are_canonical() {
        let mut random = xorshift(0x9e37_79b9_7f4a_7c15);
        let bases = [
            Builder::rect(5, 6).build(),
            Builder::hyper_cuboid(&[3, 3, 3]).build(),
            Builder::triangle(6).build(),
            Builder::complete_graph(8).build(),
        ];
        for base in &bases {
            for _ in 0..100 {
                let drop = (0..128)
                    .filter(|_| random().is_multiple_of(4))
                    .fold(0 as Nodes, |m, i| m | 1 << i);
                let position = base.play(drop & base.nodes());
                let parts = canon::parts(position.lines(), false);
                for _ in 0..5 {
                    let relabelled = relabelled(&position, &mut random);
                    assert_eq!(canon::parts(relabelled.lines(), false), parts);
                }
            }
        }
    }

    /// Highly symmetric shapes stay within the leaf budget.
    #[test]
    fn symmetric_shapes_are_cheap() {
        for builder in [
            Builder::rect(8, 8),
            Builder::hyper_cube(3, 4),
            Builder::complete_graph(12),
        ] {
            let parts = builder.build().parts();
            let shape = parts[0].shape();
            LABELLER.with_borrow_mut(|labeller| {
                labeller.search(shape.lines, &shape.classes);
                assert!(
                    labeller.leaves < LEAF_BUDGET / 4,
                    "{} leaves",
                    labeller.leaves
                );
            });
        }
    }

    #[test]
    fn swaps_are_automorphisms() {
        // Two rows over the same two columns: the rows swap, and so do the
        // columns.
        let parts = Builder::rect(2, 2).build().parts();
        let shape = parts[0].shape();
        let automorphisms = automorphisms(shape.lines, &shape.classes);
        assert!(!automorphisms.is_empty());
    }
}
