//! Shapes, labelled positions and options.
//!
//! A connected part is handled as a [`Shape`]: its lines, and its nodes
//! grouped into classes of twins (nodes on exactly the same lines), each given
//! by the lines through it and its size. Twins are interchangeable, so the
//! shape is all the game depends on, and a heap or a long arm costs one class
//! however many nodes it has. [`label`](crate::label) turns shapes into
//! canonical [`Part`]s.

use std::ops::ControlFlow;

use crate::{
    Lines, MAX_LINES, Nodes, Part, grid,
    label::{self, canonical, find, union},
    nodes_iter,
};

/// A twin class: the lines through it and its number of nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Class {
    pub lines: Lines,
    pub count: u32,
}

/// A connected part over lines `0..lines`, with at most 128 classes of
/// distinct lines.
#[derive(Clone, Debug, Default)]
pub(crate) struct Shape {
    pub lines: usize,
    pub classes: Vec<Class>,
}

// ---------------------------------------------------------------------------
// Labelled positions

/// Representative moves of reduced `lines` covering `nodes`.
pub(crate) fn moves(nodes: Nodes, lines: &[Nodes]) -> Vec<Nodes> {
    let classes = twin_classes(nodes, lines);
    let mut takes = Vec::new();
    for &line in lines {
        line_moves(line, &classes, &mut takes);
    }
    takes.sort_unstable();
    takes.dedup();
    takes
}

/// Partitions `nodes` into classes of nodes lying on exactly the same lines.
fn twin_classes(nodes: Nodes, lines: &[Nodes]) -> Vec<Nodes> {
    let mut classes = vec![nodes];
    for &line in lines {
        for i in 0..classes.len() {
            let (inside, outside) = (classes[i] & line, classes[i] & !line);
            if inside != 0 && outside != 0 {
                classes[i] = inside;
                classes.push(outside);
            }
        }
    }
    classes
}

/// Pushes every nonempty move on `line` that takes the lowest few nodes of
/// each twin class on it.
fn line_moves(line: Nodes, classes: &[Nodes], takes: &mut Vec<Nodes>) {
    let classes: Vec<Nodes> = classes.iter().copied().filter(|c| c & line != 0).collect();
    // An odometer over how many nodes are taken from each class.
    let mut taken = vec![0 as Nodes; classes.len()];
    loop {
        let Some(digit) = (0..classes.len()).find(|&i| taken[i] != classes[i]) else {
            return;
        };
        let rest = classes[digit] & !taken[digit];
        taken[digit] |= rest.isolate_lowest_one();
        taken[..digit].fill(0);
        takes.push(taken.iter().fold(0, |take, t| take | t));
    }
}

/// The parts of reduced, labelled `lines`, simplified by [`simplify`]. With
/// `grids`, parts whose lines fall into rows and columns become [`Grid`]s.
pub(crate) fn parts(lines: &[Nodes], grids: bool) -> Vec<Part> {
    let mut parts = Vec::new();
    for component in labelled_components(lines.to_vec()) {
        assert!(
            component.len() <= MAX_LINES,
            "a connected part has {} lines; at most {MAX_LINES} are supported",
            component.len()
        );
        let classes = component_classes(&component);
        let grid = grids
            .then(|| grid::from_classes(component.len(), &classes))
            .flatten();
        parts.push(grid.unwrap_or_else(|| canonical(component.len(), &classes)));
    }
    simplify(&mut parts);
    parts
}

/// The twin classes of the nodes of labelled `lines` (at most 128), over
/// lines numbered as in `lines`, sorted by lines.
pub(crate) fn component_classes(lines: &[Nodes]) -> Vec<Class> {
    let mut through = [0 as Lines; crate::MAX_NODES];
    for (i, &line) in lines.iter().enumerate() {
        nodes_iter(line).for_each(|node| through[node] |= 1 << i);
    }
    let nodes = lines.iter().fold(0, |nodes, line| nodes | line);
    let mut classes: Vec<Class> = nodes_iter(nodes)
        .map(|node| Class {
            lines: through[node],
            count: 1,
        })
        .collect();
    merge_twins(&mut classes);
    classes
}

/// Splits lines into connected components.
pub(crate) fn labelled_components(mut lines: Vec<Nodes>) -> Vec<Vec<Nodes>> {
    let mut components = Vec::new();
    while let Some(first) = lines.pop() {
        let mut nodes = first;
        let mut component = vec![first];
        loop {
            let before = component.len();
            lines.retain(|&line| {
                let touches = line & nodes != 0;
                if touches {
                    nodes |= line;
                    component.push(line);
                }
                !touches
            });
            if component.len() == before {
                break;
            }
        }
        components.push(component);
    }
    components
}

/// The canonical parts of a game given by twin classes over lines `0..128`,
/// simplified by [`simplify`]. Classes on no line are ignored, lines contained
/// in other lines dropped and classes with equal lines merged.
pub(crate) fn weighted_parts(classes: &[Class]) -> Vec<Part> {
    let mut classes: Vec<Class> = classes
        .iter()
        .copied()
        .filter(|c| c.lines != 0 && c.count > 0)
        .collect();
    merge_twins(&mut classes);
    assert!(
        classes.len() <= crate::MAX_NODES,
        "at most {} twin classes are supported",
        crate::MAX_NODES
    );
    let lines = classes.iter().fold(0, |lines, c| lines | c.lines);
    let alive = crate::first_lines(classes.len());
    let mut parts = Vec::new();
    Board::new(lines, classes).split(alive, lines, &mut parts, None);
    simplify(&mut parts);
    parts
}

/// Merges heaps into one (their nimbers XOR) and cancels equal pairs.
pub(crate) fn simplify(parts: &mut Vec<Part>) {
    let mut heap = 0;
    parts.retain(|part| {
        let size = part.heap_size();
        heap ^= size.unwrap_or(0);
        size.is_none()
    });
    if heap != 0 {
        parts.push(Part::heap(heap));
    }
    impartial::cancel_pairs(parts);
}

/// Sorts classes by lines and merges classes with equal lines.
pub(crate) fn merge_twins(classes: &mut Vec<Class>) {
    classes.sort_unstable_by_key(|c| c.lines);
    classes.dedup_by(|later, kept| {
        let twins = later.lines == kept.lines;
        if twins {
            kept.count += later.count;
        }
        twins
    });
}

/// Classes and the classes on each line, for playing moves and splitting
/// the results into canonical parts.
struct Board {
    /// The lines present.
    lines: Lines,
    classes: Vec<Class>,
    /// The classes on each line, as a set of indices into `classes`.
    on: Vec<u128>,
    /// Scratch space for one component.
    component: Vec<Class>,
    /// The lines of each component found by `split`.
    components: Vec<Lines>,
    /// Scratch space for [`invariant`].
    sums: Box<[u64; MAX_LINES]>,
}

impl Board {
    /// A board of at most 128 classes over the lines `lines`.
    fn new(lines: Lines, classes: Vec<Class>) -> Self {
        let mut on = vec![0u128; (Lines::BITS - lines.leading_zeros()) as usize];
        for (i, class) in classes.iter().enumerate() {
            nodes_iter(class.lines).for_each(|line| on[line] |= 1 << i);
        }
        Self {
            lines,
            classes,
            on,
            component: Vec::new(),
            components: Vec::new(),
            sums: Box::new([0; MAX_LINES]),
        }
    }

    /// Pushes the canonical part of every component of the classes in
    /// `alive`. Lines are reduced first: of the lines in `suspects`, those
    /// left empty or contained in another line are dropped. (Other lines
    /// must be nonempty and not contained in any line.)
    /// Returns `false`, leaving `parts` incomplete, if `filter` rejects a
    /// component.
    fn split(
        &mut self,
        alive: u128,
        suspects: Lines,
        parts: &mut Vec<Part>,
        filter: Filter,
    ) -> bool {
        let on = |line: usize| self.on[line] & alive;
        let mut present = self.lines;
        for line in nodes_iter(suspects & present) {
            let classes = on(line);
            let contained = classes == 0
                || nodes_iter(present & !(1 << line)).any(|other| classes & !on(other) == 0);
            if contained {
                present &= !(1 << line);
            }
        }
        let reduced = present != self.lines;

        self.components.clear();
        let mut rest = present;
        while rest != 0 {
            // Grow a component line by line through shared classes.
            let mut lines = rest.isolate_lowest_one();
            let mut frontier = lines;
            while frontier != 0 {
                let line = frontier.trailing_zeros() as usize;
                frontier &= frontier - 1;
                for class in nodes_iter(on(line)) {
                    let new = self.classes[class].lines & present & !lines;
                    lines |= new;
                    frontier |= new;
                }
            }
            rest &= !lines;
            self.components.push(lines);
        }

        if let Some(wanted) = filter {
            for &lines in &self.components {
                let m = lines.count_ones() as usize;
                let classes = nodes_iter(alive)
                    .map(|class| (self.classes[class].lines & lines, self.classes[class].count))
                    .filter(|&(through, _)| through != 0);
                if m > 1 && !wanted(invariant(m, classes, &mut self.sums)) {
                    return false;
                }
            }
        }

        for &lines in &self.components {
            // Its classes, with its lines numbered consecutively.
            let m = lines.count_ones() as usize;
            let compact = lines != crate::first_lines(m);
            let mut index = [0u8; MAX_LINES];
            if compact {
                for (i, line) in nodes_iter(lines).enumerate() {
                    index[line] = i as u8;
                }
            }
            self.component.clear();
            for class in nodes_iter(alive) {
                let Class {
                    lines: through,
                    count,
                } = self.classes[class];
                let through = through & lines;
                if through != 0 {
                    self.component.push(Class {
                        lines: if compact {
                            relabel(through, &index)
                        } else {
                            through
                        },
                        count,
                    });
                }
            }
            if reduced {
                // Dropping lines can leave classes on the same lines.
                merge_twins(&mut self.component);
            }
            parts.push(canonical(m, &self.component));
        }
        true
    }
}

/// A hash of a part that does not depend on how its lines are numbered, nor
/// on whether twins are merged into one class: much cheaper than
/// [`canonical`], and equal for parts with equal canonical forms. Used to
/// skip options that cannot be cached yet.
///
/// `classes` are the classes' lines (restricted to the part) with their
/// counts; `sums` is scratch space, which must be zero on the part's lines
/// and is left that way.
pub(crate) fn invariant(
    m: usize,
    classes: impl Iterator<Item = (Lines, u32)> + Clone,
    sums: &mut [u64; MAX_LINES],
) -> u64 {
    let colour = |lines: Lines| label::mix(u64::from(lines.count_ones()) | 0x5bd1 << 32);
    for (lines, count) in classes.clone() {
        let weight = colour(lines).wrapping_mul(u64::from(count));
        for line in nodes_iter(lines) {
            sums[line] = sums[line].wrapping_add(weight);
        }
    }
    // Each class contributes linearly in its count, so twins that are not
    // merged contribute what their merged class would.
    let mut total = m as u64;
    for (lines, count) in classes.clone() {
        let around = nodes_iter(lines).fold(colour(lines), |sum, line| {
            sum.wrapping_add(label::mix(sums[line]))
        });
        total = total.wrapping_add(label::mix(around).wrapping_mul(u64::from(count)));
    }
    for (lines, _) in classes {
        for line in nodes_iter(lines) {
            sums[line] = 0;
        }
    }
    label::mix(total)
}

/// The [`invariant`] of a canonical shape.
pub(crate) fn shape_invariant(shape: &Shape) -> u64 {
    let classes = shape.classes.iter().map(|c| (c.lines, c.count));
    invariant(shape.lines, classes, &mut [0; MAX_LINES])
}

/// Decides which parts are worth canonicalising, by their [`invariant`].
pub(crate) type Filter<'a> = Option<&'a dyn Fn(u64) -> bool>;

/// Maps every line `i` of `lines` to `index[i]`.
fn relabel(lines: Lines, index: &[u8; MAX_LINES]) -> Lines {
    nodes_iter(lines).fold(0, |set, line| set | 1 << index[line])
}

// ---------------------------------------------------------------------------
// Options

/// Generates the options of a canonical part one at a time until `visit`
/// breaks, each a sum of simplified parts, skipping options with a part
/// that `filter` rejects.
///
/// Moves are taken up to symmetry: only on one line of each orbit of the
/// automorphisms, and only moves that no automorphism fixing their line maps
/// to a lexicographically smaller move. That keeps at least the smallest
/// move of every orbit, so every option still appears.
pub(crate) fn visit_options(
    shape: &Shape,
    filter: Filter,
    visit: &mut dyn FnMut(Vec<Part>) -> ControlFlow<()>,
) {
    let automorphisms = label::automorphisms(shape.lines, &shape.classes);
    let mut orbits: Vec<u8> = (0..shape.lines as u8).collect();
    for gamma in &automorphisms {
        for (from, &to) in gamma.iter().enumerate() {
            union(&mut orbits, from as u8, to);
        }
    }

    let mut play = Play::new(shape);
    let (mut on, mut counts, mut take, mut image) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for line in 0..shape.lines {
        if find(&mut orbits, line as u8) != line as u8 {
            continue;
        }
        on.clear();
        on.extend((0..shape.classes.len()).filter(|&c| shape.classes[c].lines >> line & 1 == 1));
        let symmetries = stabiliser(shape, &automorphisms, line, &on);
        counts.clear();
        counts.extend(on.iter().map(|&c| shape.classes[c].count));
        // An odometer over how many nodes are taken from each class, counting
        // down from taking the whole line: large moves are more often the
        // ones a search is looking for.
        take.clone_from(&counts);
        image.resize(on.len(), 0);
        loop {
            if !symmetries
                .iter()
                .any(|perm| maps_lower(perm, &take, &mut image))
                && play
                    .take(&on, &take, filter)
                    .is_some_and(|option| visit(option).is_break())
            {
                return;
            }
            let Some(digit) = (0..on.len()).find(|&i| take[i] > 0) else {
                break;
            };
            take[digit] -= 1;
            take[..digit].copy_from_slice(&counts[..digit]);
            if take.iter().all(|&t| t == 0) {
                break;
            }
        }
    }
}

/// The automorphisms fixing `line`, as permutations of positions in `on`
/// (the classes on the line). The classes must be sorted by lines.
fn stabiliser(shape: &Shape, automorphisms: &[Vec<u8>], line: usize, on: &[usize]) -> Vec<Vec<u8>> {
    automorphisms
        .iter()
        .filter(|gamma| gamma[line] as usize == line)
        .map(|gamma| {
            on.iter()
                .map(|&class| {
                    let image = nodes_iter(shape.classes[class].lines)
                        .fold(0 as Lines, |set, l| set | 1 << gamma[l]);
                    let target = shape
                        .classes
                        .binary_search_by_key(&image, |c| c.lines)
                        .expect("an automorphism maps classes to classes");
                    on.iter()
                        .position(|&c| c == target)
                        .expect("fixes the line") as u8
                })
                .collect()
        })
        .collect()
}

/// Whether permuting `take` by `perm` gives a lexicographically smaller move.
fn maps_lower(perm: &[u8], take: &[u32], image: &mut [u32]) -> bool {
    for (i, &t) in take.iter().enumerate() {
        image[perm[i] as usize] = t;
    }
    *image < *take
}

/// Plays moves of one shape.
struct Play {
    board: Board,
    all: u128,
}

impl Play {
    fn new(shape: &Shape) -> Self {
        Self {
            board: Board::new(crate::first_lines(shape.lines), shape.classes.clone()),
            all: crate::first_lines(shape.classes.len()),
        }
    }

    /// The simplified parts after taking `take[i]` nodes of class `on[i]`,
    /// or `None` if `filter` rejects one of them.
    fn take(&mut self, on: &[usize], take: &[u32], filter: Filter) -> Option<Vec<Part>> {
        let classes = &mut self.board.classes;
        let mut emptied = 0u128;
        let mut touched = 0;
        for (&class, &t) in on.iter().zip(take) {
            classes[class].count -= t;
            if classes[class].count == 0 {
                emptied |= 1 << class;
                touched |= classes[class].lines;
            }
        }
        let mut parts = Vec::new();
        let m = self.board.on.len();
        let kept = if emptied == 0 {
            // Same incidences, so still connected and reduced.
            let wanted = m == 1
                || filter.is_none_or(|wanted| {
                    let classes = classes.iter().map(|c| (c.lines, c.count));
                    wanted(invariant(m, classes, &mut self.board.sums))
                });
            if wanted {
                parts.push(canonical(m, classes));
            }
            wanted
        } else {
            // Only lines that lost a class can have become empty or
            // contained in another line.
            self.board
                .split(self.all & !emptied, touched, &mut parts, filter)
        };
        for (&class, &t) in on.iter().zip(take) {
            self.board.classes[class].count += t;
        }
        kept.then(|| {
            simplify(&mut parts);
            parts
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twins() {
        let mut classes = twin_classes(0b1111, &[0b0111, 0b1100]);
        classes.sort_unstable();
        assert_eq!(classes, vec![0b0011, 0b0100, 0b1000]);
    }

    #[test]
    fn heap_moves() {
        // A heap of five twins has five moves: take one to five nodes.
        assert_eq!(
            moves(0b11111, &[0b11111]),
            vec![0b1, 0b11, 0b111, 0b1111, 0b11111]
        );
    }

    #[test]
    fn components_split() {
        let components = labelled_components(vec![0b0011, 0b0110, 0b1_0000]);
        assert_eq!(components.len(), 2);
    }

    #[test]
    fn relabelled_paths_agree() {
        // The path a-b-c in two labellings.
        let first = parts(&[0b011, 0b110], false);
        let second = parts(&[0b101, 0b110], false);
        assert_eq!(first, second);
    }

    #[test]
    fn heaps_merge() {
        // Heaps of 3 and 5 nodes act as one heap of 3 XOR 5 = 6.
        assert_eq!(parts(&[0b111, 0b11111000], false), vec![Part::heap(6)]);
        assert_eq!(parts(&[0b111, 0b111000], false), vec![]);
    }

    #[test]
    fn twins_are_counted() {
        // A cross: two lines through one shared node, arms of 2 and 3 nodes.
        let labelled = parts(&[0b000111, 0b111100], false);
        let weighted = weighted_parts(&[
            Class {
                lines: 0b01,
                count: 2,
            },
            Class {
                lines: 0b11,
                count: 1,
            },
            Class {
                lines: 0b10,
                count: 3,
            },
        ]);
        assert_eq!(labelled, weighted);
        assert_eq!(labelled[0].class_count(), 3);
    }
}
