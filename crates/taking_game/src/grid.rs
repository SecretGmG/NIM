//! Grids: parts whose lines fall into rows and columns.
//!
//! In a rectangle (and in a maze, whose corridors run horizontally and
//! vertically) every node lies on one row and one column. A connected part
//! of that kind is a 0/1 matrix (a node on a single line gets a crossing line
//! of its own), and two such parts are isomorphic exactly when one matrix
//! turns into the other by permuting rows, permuting columns and perhaps
//! transposing. Up to 8×8, the matrix fits in a `u64` (row `r` is
//! byte `r`), so moves, splitting and relabelling are a few bit operations
//! each, instead of the general hypergraph machinery of [`canon`](crate::canon)
//! and [`label`](crate::label).
//!
//! The relabelling is cheap rather than canonical: rows and columns are
//! sorted by their bit patterns until nothing changes, starting from both
//! orientations, and the smaller result is kept. Equal results are always
//! the same game, but the same game can end up in a few different forms,
//! costing some cache hits. Sorting is far cheaper than exact labelling, and
//! that more than makes up for the extra positions.
//!
//! Moves never leave this form: options of a grid are grids and Nim heaps.

use std::ops::ControlFlow;

use crate::{
    Lines, Part,
    canon::{Class, Filter, Shape},
    part::{Fingerprint, mix},
};

/// Rows and columns a grid can have.
const SIZE: usize = 8;

/// A connected grid with at least two rows and two columns, as a matrix in
/// sorted form.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Grid(u64);

impl Grid {
    fn new(matrix: u64) -> Self {
        // Sorting settles within a few rounds; the cap only guards against
        // a cycle, and stopping early is still a relabelling.
        let settle = |mut matrix: u64| {
            for _ in 0..2 * SIZE {
                let next = transpose(sort_rows(transpose(sort_rows(matrix))));
                if next == matrix {
                    break;
                }
                matrix = next;
            }
            matrix
        };
        Self(settle(matrix).min(settle(transpose(matrix))))
    }

    /// The grid of connected twin classes over lines `0..m`, if every class
    /// lies on at most two lines, the lines split into rows and columns
    /// (lines of one kind never share a node) and the matrix fits.
    pub(crate) fn from_classes(m: usize, classes: &[Class]) -> Option<Self> {
        if !(2..=2 * SIZE).contains(&m) {
            return None;
        }
        // Colour the lines: crossing lines get different colours.
        let mut colour = [u8::MAX; 2 * SIZE];
        colour[0] = 0;
        let mut changed = true;
        while changed {
            changed = false;
            for class in classes {
                match class.lines.count_ones() {
                    1 => {}
                    2 if class.count == 1 => {
                        let (a, b) = (
                            class.lines.trailing_zeros() as usize,
                            (Lines::BITS - 1 - class.lines.leading_zeros()) as usize,
                        );
                        match (colour[a], colour[b]) {
                            (u8::MAX, u8::MAX) => {}
                            (x, u8::MAX) => (colour[b], changed) = (1 - x, true),
                            (u8::MAX, y) => (colour[a], changed) = (1 - y, true),
                            (x, y) if x == y => return None,
                            _ => {}
                        }
                    }
                    _ => return None,
                }
            }
        }
        if colour[..m].contains(&u8::MAX) {
            // A line meeting no other line: the part is a single heap.
            return None;
        }
        // Rows and columns, and a new crossing line per node on one line.
        let mut index = [0usize; 2 * SIZE];
        let mut sizes = [0usize; 2];
        for line in 0..m {
            let kind = colour[line] as usize;
            index[line] = sizes[kind];
            sizes[kind] += 1;
        }
        for class in classes.iter().filter(|c| c.lines.count_ones() == 1) {
            let kind = colour[class.lines.trailing_zeros() as usize] as usize;
            sizes[1 - kind] += class.count as usize;
        }
        if sizes.iter().any(|&size| size > SIZE) {
            return None;
        }
        let mut next = [0, 0];
        for line in 0..m {
            next[colour[line] as usize] += 1;
        }
        let mut matrix = 0u64;
        let mut cell = |line: usize, cross: usize| {
            let (row, col) = if colour[line] == 0 {
                (index[line], cross)
            } else {
                (cross, index[line])
            };
            matrix |= 1 << (SIZE * row + col);
        };
        for class in classes {
            let first = class.lines.trailing_zeros() as usize;
            if class.lines.count_ones() == 2 {
                let second = (Lines::BITS - 1 - class.lines.leading_zeros()) as usize;
                cell(first, index[second]);
            } else {
                let kind = 1 - colour[first] as usize;
                for _ in 0..class.count {
                    cell(first, next[kind]);
                    next[kind] += 1;
                }
            }
        }
        Some(Self::new(matrix))
    }

    pub(crate) fn node_count(self) -> u64 {
        u64::from(self.0.count_ones())
    }

    pub(crate) fn fingerprint(self) -> Fingerprint {
        // Lanes seeded apart from those of encoded parts.
        Fingerprint([
            mix(self.0 ^ 0x6772_6964_0000_0001),
            mix(self.0.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x6772_6964_0000_0002),
        ])
    }

    /// A cheap hash for [`impartial::Component::invariant`].
    pub(crate) fn invariant(self) -> u64 {
        mix(self.0 ^ 0x6772_6964_0000_0003)
    }

    /// The reduced shape: lines with a single node that another line covers
    /// are dropped, and nodes left on the same lines merged.
    pub(crate) fn shape(self) -> Shape {
        let cross = transpose(self.0);
        let rows = self.0.to_le_bytes();
        let cols = cross.to_le_bytes();
        let mut line = [[usize::MAX; SIZE]; 2];
        let mut lines = 0;
        for (kind, (own, other)) in [(&rows, &cols), (&cols, &rows)].into_iter().enumerate() {
            for (i, &bits) in own.iter().enumerate() {
                let covered = bits.count_ones() == 1
                    && other[bits.trailing_zeros() as usize].count_ones() > 1;
                if bits != 0 && !covered {
                    line[kind][i] = lines;
                    lines += 1;
                }
            }
        }
        let mut classes: Vec<Class> = Vec::new();
        for (r, &bits) in rows.iter().enumerate() {
            for c in (0..SIZE).filter(|c| bits >> c & 1 == 1) {
                let through = [line[0][r], line[1][c]]
                    .into_iter()
                    .filter(|&l| l != usize::MAX)
                    .fold(0 as Lines, |set, l| set | 1 << l);
                classes.push(Class {
                    lines: through,
                    count: 1,
                });
            }
        }
        classes.sort_unstable_by_key(|c| c.lines);
        classes.dedup_by(|later, kept| {
            let twins = later.lines == kept.lines;
            if twins {
                kept.count += later.count;
            }
            twins
        });
        Shape { lines, classes }
    }

    /// Generates the options one at a time until `visit` breaks, skipping
    /// options with a grid that `filter` rejects.
    ///
    /// Moves on equal rows are the same up to relabelling, and so are moves
    /// taking equally many of a row's nodes whose columns are equal; one of
    /// each is played. Larger moves come first, as in
    /// [`canon::visit_options`](crate::canon::visit_options).
    pub(crate) fn visit_options(
        self,
        filter: Filter,
        visit: &mut dyn FnMut(Vec<Part>) -> ControlFlow<()>,
    ) {
        let transposed = transpose(self.0);
        for (view, cross) in [(self.0, transposed), (transposed, self.0)] {
            let rows = view.to_le_bytes();
            let cols = cross.to_le_bytes();
            for (r, &row) in rows.iter().enumerate() {
                if row == 0 || rows[..r].contains(&row) {
                    continue;
                }
                // The row's nodes, grouped by their columns.
                let mut groups = [0u8; SIZE];
                let mut patterns = [0u8; SIZE];
                let mut n = 0;
                for c in (0..SIZE).filter(|c| row >> c & 1 == 1) {
                    match patterns[..n].iter().position(|&p| p == cols[c]) {
                        Some(g) => groups[g] |= 1 << c,
                        None => {
                            (patterns[n], groups[n]) = (cols[c], 1 << c);
                            n += 1;
                        }
                    }
                }
                let mut counts = [0u32; SIZE];
                for g in 0..n {
                    counts[g] = groups[g].count_ones();
                }
                // An odometer over how many nodes to take from each group,
                // counting down from the whole row.
                let mut take = counts;
                loop {
                    let mut removed = 0u8;
                    for g in 0..n {
                        let mut group = groups[g];
                        for _ in 0..take[g] {
                            removed |= group.isolate_lowest_one();
                            group &= group - 1;
                        }
                    }
                    let parts = split(view & !(u64::from(removed) << (SIZE * r)));
                    let wanted = filter.is_none_or(|wanted| {
                        parts.iter().all(|part| match part.as_grid() {
                            Some(grid) => wanted(grid.invariant()),
                            None => true,
                        })
                    });
                    if wanted && visit(parts).is_break() {
                        return;
                    }
                    let Some(digit) = (0..n).find(|&g| take[g] > 0) else {
                        break;
                    };
                    take[digit] -= 1;
                    take[..digit].copy_from_slice(&counts[..digit]);
                    if take[..n].iter().all(|&t| t == 0) {
                        break;
                    }
                }
            }
        }
    }
}

/// The parts of a matrix: its connected grids and one heap for all
/// components on a single row or column, with equal pairs cancelled.
fn split(matrix: u64) -> Vec<Part> {
    let rows = matrix.to_le_bytes();
    let mut left: u8 = 0;
    for (r, &row) in rows.iter().enumerate() {
        if row != 0 {
            left |= 1 << r;
        }
    }
    let mut parts = Vec::new();
    let mut heap = 0;
    while left != 0 {
        // Grow a component through shared columns.
        let first = left.trailing_zeros() as usize;
        let (mut taken, mut cols) = (1u8 << first, rows[first]);
        loop {
            let mut grown = false;
            let mut rest = left & !taken;
            while rest != 0 {
                let r = rest.trailing_zeros() as usize;
                rest &= rest - 1;
                if rows[r] & cols != 0 {
                    taken |= 1 << r;
                    cols |= rows[r];
                    grown = true;
                }
            }
            if !grown {
                break;
            }
        }
        left &= !taken;
        let component = matrix & row_bytes(taken);
        if taken.count_ones() == 1 || cols.count_ones() == 1 {
            heap ^= component.count_ones();
        } else {
            parts.push(Part::from_grid(Grid::new(component)));
        }
    }
    if heap != 0 {
        parts.push(Part::heap(heap));
    }
    impartial::cancel_pairs(&mut parts);
    parts
}

/// The bytes of the rows in `rows`.
fn row_bytes(rows: u8) -> u64 {
    (0..SIZE)
        .filter(|r| rows >> r & 1 == 1)
        .fold(0, |mask, r| mask | 0xff << (SIZE * r))
}

/// Sorts the rows by their number of nodes, then by their bits.
fn sort_rows(matrix: u64) -> u64 {
    let mut rows = matrix.to_le_bytes();
    rows.sort_unstable_by_key(|&row| (row.count_ones(), row));
    u64::from_le_bytes(rows)
}

/// Swaps rows and columns.
fn transpose(mut matrix: u64) -> u64 {
    for (shift, mask) in [
        (7, 0x00aa_00aa_00aa_00aa),
        (14, 0x0000_cccc_0000_cccc),
        (28, 0x0000_0000_f0f0_f0f0),
    ] {
        let swap = (matrix ^ (matrix >> shift)) & mask;
        matrix ^= swap ^ (swap << shift);
    }
    matrix
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Builder, Evaluator, Nodes, Position, canon};

    /// The rows and columns of a matrix as a position, row `r` and column
    /// `c` meeting at node `8r + c`.
    fn position(matrix: u64) -> Position {
        let lines = (0..SIZE).flat_map(|i| {
            let row = Nodes::from(matrix >> (SIZE * i) & 0xff) << (SIZE * i);
            let col = (0..SIZE)
                .filter(|&r| matrix >> (SIZE * r + i) & 1 == 1)
                .fold(0 as Nodes, |col, r| col | 1 << (SIZE * r + i));
            [row, col]
        });
        Position::new(lines)
    }

    #[test]
    fn transpose_swaps_rows_and_columns() {
        for r in 0..SIZE {
            for c in 0..SIZE {
                assert_eq!(transpose(1 << (SIZE * r + c)), 1 << (SIZE * c + r));
            }
        }
    }

    #[test]
    fn grids_are_recognised() {
        let grid = |builder: Builder| {
            let parts = builder.build().parts();
            parts.len() == 1 && parts[0].as_grid().is_some()
        };
        assert!(grid(Builder::rect(2, 2)));
        assert!(grid(Builder::rect(8, 8)));
        assert!(grid(Builder::rect(3, 7)));
        assert!(!grid(Builder::rect(9, 3)));
        assert!(!grid(Builder::rect(1, 5)));
        assert!(!grid(Builder::triangle(4)));
        assert!(!grid(Builder::hyper_cube(3, 2)));
        // An odd cycle of lines cannot be split into rows and columns.
        assert!(!grid(Builder::complete_graph(3)));
        assert!(!grid(Builder::complete_graph(4)));
        // Loose nodes on a line become extra crossing lines.
        assert!(grid(Builder::from_lines(vec![
            vec![0, 1, 2],
            vec![2, 3],
            vec![3, 4, 5, 6]
        ])));
    }

    #[test]
    fn shapes_match_the_general_form() {
        // Every subset of a 4×4 grid.
        for bits in 0u32..1 << 16 {
            let matrix = (0..4).fold(0u64, |m, r| {
                m | u64::from(bits >> (4 * r) & 0xf) << (SIZE * r)
            });
            let position = position(matrix);
            let general = canon::parts(position.lines(), false);
            let parts = position.parts();
            let reshaped: Vec<Part> = parts
                .iter()
                .flat_map(|part| match part.as_grid() {
                    Some(grid) => {
                        let shape = grid.shape();
                        vec![crate::label::canonical(shape.lines, &shape.classes)]
                    }
                    None => vec![part.clone()],
                })
                .collect();
            let mut reshaped = reshaped;
            canon::simplify(&mut reshaped);
            assert_eq!(reshaped, general, "{matrix:x}");
        }
    }

    #[test]
    fn nimbers_match_the_general_form() {
        let evaluator = Evaluator::with_threads(4);
        for bits in 0u32..1 << 16 {
            let matrix = (0..4).fold(0u64, |m, r| {
                m | u64::from(bits >> (4 * r) & 0xf) << (SIZE * r)
            });
            let position = position(matrix);
            let general = canon::parts(position.lines(), false);
            assert_eq!(
                evaluator.nimber(&position.parts()),
                evaluator.nimber(&general),
                "{matrix:x}"
            );
        }
    }
}
