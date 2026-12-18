//! Grids: parts whose lines fall into rows and columns.
//!
//! In a rectangle (and in a maze, whose corridors run horizontally and
//! vertically) every node lies on one row and one column. A connected part
//! of that kind is a 0/1 matrix (a node on a single line gets a crossing line
//! of its own), and two such parts are isomorphic exactly when one matrix
//! turns into the other by permuting rows, permuting columns and perhaps
//! transposing. Moves, splitting and relabelling are then a few bit
//! operations each, instead of the general hypergraph machinery of
//! [`canon`](crate::canon) and [`label`](crate::label).
//!
//! Matrices come in two sizes, both implementing [`Matrix`]:
//!
//! * up to 8×8 in a `u64`, row `r` being byte `r`: rectangles up to 8×8 and
//!   everything they turn into;
//! * up to 16×16 in a [`Wide`] matrix of sixteen `u16` rows, for larger
//!   boards. Its options that fit in 8×8 become `u64` grids, so every grid
//!   that fits the small form has it, and no game has forms of both sizes.
//!
//! The relabelling is cheap rather than canonical: rows and columns are
//! sorted by their bit patterns until nothing changes, starting from both
//! orientations, and the smaller result is kept. Equal results are always
//! the same game, but the same game can end up in a few different forms,
//! costing some cache hits. Sorting is far cheaper than exact labelling, and
//! that more than makes up for the extra positions.
//!
//! Moves never leave this form: options of a grid are grids and Nim heaps.

use std::{fmt::Debug, hash::Hash, ops::ControlFlow};

use crate::{
    Lines, Part,
    canon::{Class, Filter, Shape, merge_twins},
    part::{Fingerprint, mix},
};

/// The largest number of rows (and columns) of any grid.
const MAX_SIZE: usize = 16;

/// A square 0/1 matrix of `SIZE` rows and columns, row `r` being a set of
/// columns.
pub(crate) trait Matrix: Copy + Eq + Ord + Hash + Debug {
    const SIZE: usize;

    fn zero() -> Self;
    fn row(&self, r: usize) -> u16;
    fn set_row(&mut self, r: usize, bits: u16);
    fn transpose(self) -> Self;
    /// Sorts the rows by their number of nodes, then by their bits.
    fn sort_rows(self) -> Self;
    fn count_ones(&self) -> u32;
    /// The part of a connected grid with this matrix: the smallest form it
    /// fits in.
    fn into_part(self) -> Part;
}

impl Matrix for u64 {
    const SIZE: usize = 8;

    fn zero() -> Self {
        0
    }

    #[inline]
    fn row(&self, r: usize) -> u16 {
        u16::from((self >> (8 * r)) as u8)
    }

    #[inline]
    fn set_row(&mut self, r: usize, bits: u16) {
        *self = *self & !(0xff << (8 * r)) | u64::from(bits as u8) << (8 * r);
    }

    fn transpose(mut self) -> Self {
        for (shift, mask) in [
            (7, 0x00aa_00aa_00aa_00aa),
            (14, 0x0000_cccc_0000_cccc),
            (28, 0x0000_0000_f0f0_f0f0),
        ] {
            let swap = (self ^ (self >> shift)) & mask;
            self ^= swap ^ (swap << shift);
        }
        self
    }

    fn sort_rows(self) -> Self {
        let mut rows = self.to_le_bytes();
        rows.sort_unstable_by_key(|&row| (row.count_ones(), row));
        u64::from_le_bytes(rows)
    }

    fn count_ones(&self) -> u32 {
        u64::count_ones(*self)
    }

    fn into_part(self) -> Part {
        Part::from_grid(Grid::new(self))
    }
}

/// A matrix of up to 16×16, as sixteen rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Wide([u16; 16]);

impl Matrix for Wide {
    const SIZE: usize = 16;

    fn zero() -> Self {
        Self([0; 16])
    }

    #[inline]
    fn row(&self, r: usize) -> u16 {
        self.0[r]
    }

    #[inline]
    fn set_row(&mut self, r: usize, bits: u16) {
        self.0[r] = bits;
    }

    fn transpose(self) -> Self {
        // Four 8×8 blocks, each transposed as a `u64`; the off-diagonal
        // blocks trade places.
        let mut blocks = [0u64; 4];
        for (r, &row) in self.0.iter().enumerate() {
            for half in 0..2 {
                blocks[2 * (r / 8) + half] |= u64::from((row >> (8 * half)) as u8) << (8 * (r % 8));
            }
        }
        let blocks = [blocks[0], blocks[2], blocks[1], blocks[3]].map(Matrix::transpose);
        let mut rows = [0u16; 16];
        for (r, row) in rows.iter_mut().enumerate() {
            for half in 0..2 {
                *row |=
                    u16::from((blocks[2 * (r / 8) + half] >> (8 * (r % 8))) as u8) << (8 * half);
            }
        }
        Self(rows)
    }

    fn sort_rows(self) -> Self {
        let mut keys = self.0.map(|row| row.count_ones() << 16 | u32::from(row));
        keys.sort_unstable();
        Self(keys.map(|key| key as u16))
    }

    fn count_ones(&self) -> u32 {
        self.0.iter().map(|row| row.count_ones()).sum()
    }

    fn into_part(self) -> Part {
        let rows = self.0.iter().filter(|&&row| row != 0).count();
        let cols = self.0.iter().fold(0, |cols, row| cols | row);
        if rows > 8 || cols.count_ones() > 8 {
            return Part::from_wide(Grid::new(self));
        }
        // It fits in a `u64`: keep its nonzero rows and columns.
        let mut small = 0u64;
        for (r, &row) in self.0.iter().filter(|&&row| row != 0).enumerate() {
            small.set_row(r, compress(row, cols));
        }
        small.into_part()
    }
}

/// The bits of `bits` at the positions of `mask`, packed to the bottom.
fn compress(bits: u16, mut mask: u16) -> u16 {
    let mut packed = 0;
    let mut i = 0;
    while mask != 0 {
        let low = mask.isolate_lowest_one();
        if bits & low != 0 {
            packed |= 1 << i;
        }
        mask ^= low;
        i += 1;
    }
    packed
}

/// A connected grid with at least two rows and two columns, as a matrix in
/// sorted form.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Grid<M>(M);

impl<M: Matrix> Grid<M> {
    fn new(matrix: M) -> Self {
        // Sorting settles within a few rounds; the cap only guards against
        // a cycle, and stopping early is still a relabelling.
        let settle = |mut matrix: M| {
            for _ in 0..2 * M::SIZE {
                let next = matrix.sort_rows().transpose().sort_rows().transpose();
                if next == matrix {
                    break;
                }
                matrix = next;
            }
            matrix
        };
        Self(settle(matrix).min(settle(matrix.transpose())))
    }

    /// The sorted matrix.
    pub(crate) fn matrix(self) -> M {
        self.0
    }

    pub(crate) fn node_count(self) -> u64 {
        u64::from(self.0.count_ones())
    }

    /// The reduced shape: lines with a single node that another line covers
    /// are dropped, and nodes left on the same lines merged.
    pub(crate) fn shape(self) -> Shape {
        let cross = self.0.transpose();
        let mut line = [[usize::MAX; MAX_SIZE]; 2];
        let mut lines = 0;
        for (kind, (own, other)) in [(self.0, cross), (cross, self.0)].into_iter().enumerate() {
            for (i, slot) in line[kind][..M::SIZE].iter_mut().enumerate() {
                let bits = own.row(i);
                let covered = bits.count_ones() == 1
                    && other.row(bits.trailing_zeros() as usize).count_ones() > 1;
                if bits != 0 && !covered {
                    *slot = lines;
                    lines += 1;
                }
            }
        }
        let mut classes: Vec<Class> = Vec::new();
        for r in 0..M::SIZE {
            let bits = self.0.row(r);
            for c in (0..M::SIZE).filter(|c| bits >> c & 1 == 1) {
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
        merge_twins(&mut classes);
        Shape { lines, classes }
    }

    /// Generates the options one at a time until `visit` breaks, skipping
    /// options with a grid that `filter` rejects.
    ///
    /// Moves on equal rows are the same up to relabelling, and so are moves
    /// taking equally many of a row's nodes whose columns are equal; one of
    /// each is played. A row with a single node whose column has others
    /// offers no move its column does not. Larger moves come first, as in
    /// [`canon::visit_options`](crate::canon::visit_options).
    pub(crate) fn visit_options(
        self,
        filter: Filter,
        visit: &mut dyn FnMut(Vec<Part>) -> ControlFlow<()>,
    ) {
        let transposed = self.0.transpose();
        for (view, cross) in [(self.0, transposed), (transposed, self.0)] {
            let mut rows = [0u16; MAX_SIZE];
            let mut cols = [0u16; MAX_SIZE];
            for i in 0..M::SIZE {
                rows[i] = view.row(i);
                cols[i] = cross.row(i);
            }
            for r in 0..M::SIZE {
                let row = rows[r];
                if row == 0
                    || rows[..r].contains(&row)
                    || row.count_ones() == 1 && cols[row.trailing_zeros() as usize].count_ones() > 1
                {
                    continue;
                }
                // The row's nodes, grouped by their columns.
                let mut groups = [0u16; MAX_SIZE];
                let mut patterns = [0u16; MAX_SIZE];
                let mut n = 0;
                for c in (0..M::SIZE).filter(|c| row >> c & 1 == 1) {
                    match patterns[..n].iter().position(|&p| p == cols[c]) {
                        Some(g) => groups[g] |= 1 << c,
                        None => {
                            (patterns[n], groups[n]) = (cols[c], 1 << c);
                            n += 1;
                        }
                    }
                }
                let mut counts = [0u32; MAX_SIZE];
                for g in 0..n {
                    counts[g] = groups[g].count_ones();
                }
                // An odometer over how many nodes to take from each group,
                // counting down from the whole row.
                let mut take = counts;
                loop {
                    let mut removed = 0u16;
                    for g in 0..n {
                        let mut group = groups[g];
                        for _ in 0..take[g] {
                            removed |= group.isolate_lowest_one();
                            group &= group - 1;
                        }
                    }
                    let mut next = view;
                    next.set_row(r, row & !removed);
                    let parts = split(next);
                    let wanted = filter.is_none_or(|wanted| {
                        parts
                            .iter()
                            .all(|part| part.grid_invariant().is_none_or(wanted))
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

impl Grid<u64> {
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
}

impl Grid<Wide> {
    fn words(self) -> [u64; 4] {
        let mut words = [0u64; 4];
        for (r, &row) in self.0.0.iter().enumerate() {
            words[r / 4] |= u64::from(row) << (16 * (r % 4));
        }
        words
    }

    pub(crate) fn fingerprint(self) -> Fingerprint {
        // Two chained lanes, seeded apart from those of all other parts.
        let (mut a, mut b) = (0x7769_6465_0000_0001u64, 0x7769_6465_0000_0002u64);
        for word in self.words() {
            a = mix(a ^ word);
            b = mix(b.wrapping_add(word).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        }
        Fingerprint([mix(a ^ b.rotate_left(29)), mix(b ^ a.rotate_left(41))])
    }

    pub(crate) fn invariant(self) -> u64 {
        self.words()
            .into_iter()
            .fold(0x7769_6465_0000_0003, |hash, word| mix(hash ^ word))
    }
}

/// The grid part of connected twin classes over lines `0..m`, if every
/// class lies on at most two lines, the lines split into rows and columns
/// (lines of one kind never share a node) and the matrix fits.
pub(crate) fn from_classes(m: usize, classes: &[Class]) -> Option<Part> {
    if !(2..=2 * MAX_SIZE).contains(&m) {
        return None;
    }
    // Colour the lines: crossing lines get different colours.
    let mut colour = [u8::MAX; 2 * MAX_SIZE];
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
    let mut index = [0usize; 2 * MAX_SIZE];
    let mut sizes = [0usize; 2];
    for line in 0..m {
        let kind = colour[line] as usize;
        index[line] = sizes[kind];
        sizes[kind] += 1;
    }
    let mut next = sizes;
    for class in classes.iter().filter(|c| c.lines.count_ones() == 1) {
        let kind = colour[class.lines.trailing_zeros() as usize] as usize;
        sizes[1 - kind] += class.count as usize;
    }
    if sizes.iter().any(|&size| size > MAX_SIZE) {
        return None;
    }
    let mut matrix = Wide::zero();
    let mut cell = |line: usize, cross: usize| {
        let (row, col) = if colour[line] == 0 {
            (index[line], cross)
        } else {
            (cross, index[line])
        };
        let bits = matrix.row(row);
        matrix.set_row(row, bits | 1 << col);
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
    Some(matrix.into_part())
}

/// The parts of a matrix: its connected grids and one heap for all
/// components on a single row or column, with equal pairs cancelled.
fn split<M: Matrix>(matrix: M) -> Vec<Part> {
    let mut all: u32 = 0;
    for r in 0..M::SIZE {
        if matrix.row(r) != 0 {
            all |= 1 << r;
        }
    }
    let mut left = all;
    let mut parts = Vec::new();
    let mut heap = 0;
    while left != 0 {
        // Grow a component through shared columns.
        let first = left.trailing_zeros() as usize;
        let (mut taken, mut cols) = (1u32 << first, matrix.row(first));
        loop {
            let mut grown = false;
            let mut rest = left & !taken;
            while rest != 0 {
                let r = rest.trailing_zeros() as usize;
                rest &= rest - 1;
                if matrix.row(r) & cols != 0 {
                    taken |= 1 << r;
                    cols |= matrix.row(r);
                    grown = true;
                }
            }
            if !grown {
                break;
            }
        }
        left &= !taken;
        if taken == all {
            // The whole matrix is one component.
            if taken.count_ones() == 1 || cols.count_ones() == 1 {
                heap = matrix.count_ones();
            } else {
                parts.push(matrix.into_part());
            }
            break;
        }
        let mut component = M::zero();
        let mut rows = taken;
        while rows != 0 {
            let r = rows.trailing_zeros() as usize;
            component.set_row(r, matrix.row(r));
            rows &= rows - 1;
        }
        if taken.count_ones() == 1 || cols.count_ones() == 1 {
            // A single row or column: a heap of all its nodes.
            heap ^= component.count_ones();
        } else {
            parts.push(component.into_part());
        }
    }
    if heap != 0 {
        parts.push(Part::heap(heap));
    }
    impartial::cancel_pairs(&mut parts);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Builder, Evaluator, Nodes, Position, canon};

    fn random_wide(random: &mut impl FnMut() -> u64) -> Wide {
        let mut rows = [0u16; 16];
        for row in &mut rows {
            *row = (random() & random()) as u16;
        }
        Wide(rows)
    }

    fn xorshift(mut state: u64) -> impl FnMut() -> u64 {
        move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        }
    }

    #[test]
    fn transpose_swaps_rows_and_columns() {
        for r in 0..8 {
            for c in 0..8 {
                assert_eq!(Matrix::transpose(1u64 << (8 * r + c)), 1 << (8 * c + r));
            }
        }
        for r in 0..16 {
            for c in 0..16 {
                let mut matrix = Wide::zero();
                matrix.set_row(r, 1 << c);
                let mut expected = Wide::zero();
                expected.set_row(c, 1 << r);
                assert_eq!(matrix.transpose(), expected);
            }
        }
        let mut random = xorshift(0x1234_5678_9abc_def1);
        for _ in 0..100 {
            let matrix = random_wide(&mut random);
            assert_eq!(matrix.transpose().transpose(), matrix);
        }
    }

    #[test]
    fn grids_are_recognised() {
        let grid = |builder: Builder| {
            let parts = builder.build().parts();
            parts.len() == 1 && parts[0].grid_invariant().is_some()
        };
        assert!(grid(Builder::rect(2, 2)));
        assert!(grid(Builder::rect(8, 8)));
        assert!(grid(Builder::rect(3, 7)));
        assert!(grid(Builder::rect(9, 3)));
        assert!(grid(Builder::rect(11, 11)));
        assert!(grid(Builder::rect(16, 8)));
        assert!(!grid(Builder::rect(17, 2)));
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
    fn small_grids_use_the_small_form() {
        let small = |builder: Builder| builder.build().parts()[0].as_grid().is_some();
        assert!(small(Builder::rect(8, 8)));
        assert!(small(Builder::rect(3, 8)));
        assert!(!small(Builder::rect(3, 9)));
        // Options of wide grids are wide only if they do not fit in 8×8.
        let mut counts = [0, 0];
        for (rows, cols) in [(3, 9), (2, 12), (9, 9)] {
            let wide = Builder::rect(rows, cols).build().parts().remove(0);
            for option in impartial::Component::options(&wide) {
                for part in option {
                    if let Some(Grid(matrix)) = part.as_wide() {
                        let used = (0..16).filter(|&r| matrix.row(r) != 0).count();
                        let cols = (0..16).fold(0, |cols, r| cols | matrix.row(r));
                        assert!(used > 8 || cols.count_ones() > 8, "{matrix:?}");
                        counts[0] += 1;
                    } else if part.as_grid().is_some() {
                        counts[1] += 1;
                    }
                }
            }
        }
        assert!(counts[0] > 0 && counts[1] > 0, "{counts:?}");
    }

    /// The rows and columns of a `rows × cols` board as a position, with
    /// the cells in the mask `cells` (cell `cols·r + c`).
    fn board(rows: usize, cols: usize, cells: u128) -> Position {
        assert!(rows * cols <= 128);
        let on = |r: usize, c: usize| cells >> (r * cols + c) & 1 == 1;
        let rows_lines = (0..rows).map(|r| {
            (0..cols)
                .filter(|&c| on(r, c))
                .fold(0 as Nodes, |l, c| l | 1 << (r * cols + c))
        });
        let cols_lines = (0..cols).map(|c| {
            (0..rows)
                .filter(|&r| on(r, c))
                .fold(0 as Nodes, |l, r| l | 1 << (r * cols + c))
        });
        Position::new(rows_lines.chain(cols_lines).collect::<Vec<_>>())
    }

    /// `count` random masks of `size` cells of a `rows × cols` board.
    fn random_boards(seed: u64, rows: usize, cols: usize, size: u32, count: usize) -> Vec<u128> {
        let mut random = xorshift(seed);
        (0..count)
            .map(|_| {
                let mut cells = 0u128;
                while cells.count_ones() < size {
                    cells |= 1 << (random() as usize % (rows * cols));
                }
                cells
            })
            .collect()
    }

    /// Compares the grid form of positions on a `rows × cols` board, each
    /// given as a mask of its cells, with the general form: their shapes
    /// relabel to the same canonical parts and their nimbers agree.
    fn check_against_general(cells: &[u128], rows: usize, cols: usize) {
        let evaluator = Evaluator::with_threads(4);
        for &bits in cells {
            let position = board(rows, cols, bits);
            let general = canon::parts(position.lines(), false);
            let parts = position.parts();
            let mut reshaped: Vec<Part> = parts
                .iter()
                .map(|part| {
                    let shape = part.shape();
                    crate::label::canonical(shape.lines, &shape.classes)
                })
                .collect();
            canon::simplify(&mut reshaped);
            assert_eq!(reshaped, general, "{bits:x}");
            assert_eq!(
                evaluator.nimber(&parts),
                evaluator.nimber(&general),
                "{bits:x}"
            );
        }
    }

    #[test]
    fn shapes_match_the_general_form() {
        // Every subset of a 4×4 board.
        let cells: Vec<u128> = (0..1 << 16).collect();
        check_against_general(&cells, 4, 4);
    }

    #[test]
    fn wide_shapes_match_the_general_form() {
        // Long thin boards, so components wider than 8 are common.
        check_against_general(&random_boards(0x2545_f491_4f6c_dd1d, 5, 11, 14, 400), 5, 11);
        check_against_general(&random_boards(0x5851_f42d_4c95_7f2d, 3, 16, 15, 200), 3, 16);
        // Boards with both more than 8 rows and more than 8 columns.
        check_against_general(
            &random_boards(0x1405_7b7e_f767_814f, 11, 11, 16, 200),
            11,
            11,
        );
        check_against_general(&random_boards(0x9e37_79b9_7f4a_7c15, 9, 14, 17, 100), 9, 14);
    }

    /// The same games given as weighted twin classes (never grids) have the
    /// same nimbers, for small and wide grids alike.
    #[test]
    fn weighted_parts_match_grids() {
        let evaluator = Evaluator::with_threads(4);
        let mut boards: Vec<(usize, usize, u128)> = random_boards(0x0bad_cafe, 7, 7, 15, 100)
            .into_iter()
            .map(|cells| (7, 7, cells))
            .collect();
        boards.extend(
            random_boards(0xfeed_beef, 10, 12, 16, 100)
                .into_iter()
                .map(|cells| (10, 12, cells)),
        );
        for (rows, cols, cells) in boards {
            let parts = board(rows, cols, cells).parts();
            for part in &parts {
                let weighted = crate::weighted_parts(part.classes());
                assert_eq!(
                    evaluator.nimber(std::slice::from_ref(part)),
                    evaluator.nimber(&weighted),
                    "{rows}×{cols} {cells:x}"
                );
            }
        }
    }

    /// Grids that fit in 8×8 keep the fingerprints they had before wide
    /// grids existed, so persisted caches stay valid.
    #[test]
    fn small_fingerprints_are_stable() {
        for (rows, cols, expected) in [
            (2, 2, 0xf9ee9cd3447933e8_95a4d4d927efa294u128),
            (3, 3, 0xcfaaacad8a21bd50_c9713c8520754357),
            (2, 8, 0xec31bda44aa28868_f18c31f0f6d14f31),
            (5, 7, 0x7daab46232845ae4_5436d5fe47dfb37d),
            (8, 8, 0x595ee46b132d041d_424eaff453026e6c),
            // A single line is an encoded heap.
            (1, 5, 0xa1cd2404d545f686_04407663a478dc1f),
        ] {
            let parts = Builder::rect(rows, cols).build().parts();
            let [a, b] = parts[0].fingerprint().0;
            assert_eq!(
                u128::from(a) << 64 | u128::from(b),
                expected,
                "{rows}×{cols}"
            );
        }
    }

    /// Components on a single column are heaps of all their nodes, and
    /// heaps that cancel do not make the rest look like the whole matrix.
    #[test]
    fn split_counts_column_heaps() {
        // A column of three nodes (rows 0..3, column 0): a heap of 3.
        let column = 0x01_01_01u64;
        assert_eq!(split(column), vec![Part::heap(3)]);
        let mut wide = Wide::zero();
        (0..3).for_each(|r| wide.set_row(r, 1));
        assert_eq!(split(wide), vec![Part::heap(3)]);
        // Two single nodes (heaps cancelling to zero) and a 2×2 block.
        let matrix = 0x02_00_0c_0cu64 << 8 | 0x10;
        let parts = split(matrix);
        assert_eq!(parts, vec![0x0c_0cu64.into_part()]);
        // A row of two nodes and a column of three: heaps 2 and 3 give 1.
        let matrix = 0x03u64 | 0x80_80_80 << 8;
        assert_eq!(split(matrix), vec![Part::heap(1)]);
    }

    #[test]
    fn small_rectangles() {
        let evaluator = Evaluator::with_threads(2);
        for (rows, cols, nimber) in [
            (1, 3, 3),
            (2, 2, 0),
            (3, 3, 0),
            (2, 5, 1),
            (3, 9, 4),
            (3, 10, 8),
            (2, 13, 1),
        ] {
            let parts = Builder::rect(rows, cols).build().parts();
            assert_eq!(evaluator.nimber(&parts), nimber, "{rows}×{cols}");
        }
    }

    #[test]
    fn compress_packs_bits() {
        assert_eq!(compress(0b1010_0110, 0b1110_0100), 0b1011);
        assert_eq!(compress(0xffff, 0x0f0f), 0xff);
    }
}
