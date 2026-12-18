use std::{
    cmp::Ordering,
    fmt,
    hash::{Hash, Hasher},
    ops::ControlFlow,
};

use crate::{
    Lines, Nodes,
    canon::{self, Class, Shape},
    grid::{Grid, Wide},
    symmetry,
};

/// A connected taking game in normal form, used as an evaluator cache key.
///
/// Most parts are encoded in canonical form. Nodes on exactly the same lines
/// ("twins") are interchangeable, so such a part is stored as its classes of
/// twins: the lines through each class and its size. The words are a header
/// (line count, class count, size width) followed by one bit field per class,
/// ordered canonically. Parts of up to three words, which is most of them,
/// are stored inline without a heap allocation.
///
/// Parts whose lines fall into rows and columns, as in rectangles and mazes,
/// are stored as bit matrices instead (see [`grid`](crate::grid)), which is
/// much faster to play on.
#[derive(Clone)]
pub struct Part(Repr);

#[derive(Clone)]
enum Repr {
    Inline([u64; INLINE]),
    Boxed(Box<[u64]>),
    Grid(Grid<u64>),
    Wide(Grid<Wide>),
}

/// What parts are compared and hashed by.
#[derive(PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Form<'a> {
    Encoded(&'a [u64]),
    Grid(Grid<u64>),
    Wide(Grid<Wide>),
}

const INLINE: usize = 3;
const HEADER: usize = 24;
impl Part {
    /// A Nim heap of `n > 0` nodes: one line.
    pub fn heap(n: u32) -> Self {
        assert!(n > 0, "a heap has at least one node");
        let mut words = Vec::new();
        encode(1, width(n), std::iter::once((1, n)), &mut words);
        Self::from_encoded(&words)
    }

    /// The part of an encoded shape, see [`encode`].
    pub(crate) fn from_encoded(words: &[u64]) -> Self {
        if words.len() <= INLINE {
            let mut inline = [0; INLINE];
            inline[..words.len()].copy_from_slice(words);
            Self(Repr::Inline(inline))
        } else {
            Self(Repr::Boxed(words.into()))
        }
    }

    pub(crate) fn from_grid(grid: Grid<u64>) -> Self {
        Self(Repr::Grid(grid))
    }

    pub(crate) fn from_wide(grid: Grid<Wide>) -> Self {
        Self(Repr::Wide(grid))
    }

    /// The grid, if this part is one that fits in 8×8.
    pub(crate) fn as_grid(&self) -> Option<Grid<u64>> {
        match self.0 {
            Repr::Grid(grid) => Some(grid),
            _ => None,
        }
    }

    /// The grid, if this part is one too large for 8×8.
    #[cfg(test)]
    pub(crate) fn as_wide(&self) -> Option<Grid<Wide>> {
        match self.0 {
            Repr::Wide(grid) => Some(grid),
            _ => None,
        }
    }

    /// The invariant of a grid part; `None` for other parts.
    pub(crate) fn grid_invariant(&self) -> Option<u64> {
        match self.0 {
            Repr::Grid(grid) => Some(grid.invariant()),
            Repr::Wide(grid) => Some(grid.invariant()),
            _ => None,
        }
    }

    fn form(&self) -> Form<'_> {
        match &self.0 {
            Repr::Inline(words) => Form::Encoded(&words[..word_count(words[0])]),
            Repr::Boxed(words) => Form::Encoded(words),
            Repr::Grid(grid) => Form::Grid(*grid),
            Repr::Wide(grid) => Form::Wide(*grid),
        }
    }

    /// The 128-bit fingerprint the evaluator caches this part under.
    pub fn fingerprint(&self) -> Fingerprint {
        let words = match self.form() {
            Form::Encoded(words) => words,
            Form::Grid(grid) => return grid.fingerprint(),
            Form::Wide(grid) => return grid.fingerprint(),
        };
        let length = words.len() as u64;
        let (mut a, mut b) = (
            0x243f_6a88_85a3_08d3 ^ length,
            0x1319_8a2e_0370_7344 ^ length,
        );
        // Two lanes of chained bijective mixing: inputs of equal length that
        // differ in a single word never collide in either lane.
        for &word in words {
            a = mix(a ^ word);
            b = mix(b.wrapping_add(word).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        }
        Fingerprint([mix(a ^ b.rotate_left(29)), mix(b ^ a.rotate_left(41))])
    }

    /// The number of lines.
    pub fn line_count(&self) -> usize {
        match self.form() {
            Form::Encoded(words) => fields(words[0]).0,
            Form::Grid(grid) => grid.shape().lines,
            Form::Wide(grid) => grid.shape().lines,
        }
    }

    /// The number of twin classes.
    pub fn class_count(&self) -> usize {
        match self.form() {
            Form::Encoded(words) => fields(words[0]).1,
            Form::Grid(grid) => grid.shape().classes.len(),
            Form::Wide(grid) => grid.shape().classes.len(),
        }
    }

    /// The number of nodes.
    pub fn node_count(&self) -> u64 {
        match self.form() {
            Form::Encoded(words) => encoded_classes(words)
                .map(|(_, count)| u64::from(count))
                .sum(),
            Form::Grid(grid) => grid.node_count(),
            Form::Wide(grid) => grid.node_count(),
        }
    }

    /// The size of the heap, if this part is a single line.
    pub(crate) fn heap_size(&self) -> Option<u32> {
        match self.form() {
            Form::Encoded(words) if fields(words[0]).0 == 1 => {
                Some(encoded_classes(words).map(|(_, count)| count).sum())
            }
            _ => None,
        }
    }

    /// The twin classes: the lines through each class and its size.
    pub fn classes(&self) -> Vec<(Lines, u32)> {
        self.shape()
            .classes
            .iter()
            .map(|c| (c.lines, c.count))
            .collect()
    }

    pub(crate) fn shape(&self) -> Shape {
        match self.form() {
            Form::Encoded(words) => Shape {
                lines: fields(words[0]).0,
                classes: encoded_classes(words)
                    .map(|(lines, count)| Class { lines, count })
                    .collect(),
            },
            Form::Grid(grid) => grid.shape(),
            Form::Wide(grid) => grid.shape(),
        }
    }

    /// The lines over nodes `0..node_count()`, twins numbered consecutively.
    /// Panics if the part has more than 128 nodes.
    pub fn lines(&self) -> Vec<Nodes> {
        let mut lines = vec![0 as Nodes; self.line_count()];
        let mut node = 0;
        for (through, count) in self.classes() {
            for _ in 0..count {
                for line in crate::nodes_iter(through) {
                    lines[line] |= 1 << node;
                }
                node += 1;
            }
        }
        lines
    }
}

/// A 128-bit fingerprint of a [`Part`], the key of the evaluator's cache.
///
/// Storing fingerprints instead of parts keeps every cache entry at 24 bytes
/// and avoids a heap allocation per entry. Two different parts get the same
/// fingerprint with probability about 2⁻¹²⁸, so even among 10⁹ cached parts
/// a collision has odds of about 10⁻²¹: far below those of a memory error.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Fingerprint(pub [u64; 2]);

/// The classes of an encoded part.
fn encoded_classes(words: &[u64]) -> impl Iterator<Item = (Lines, u32)> + '_ {
    let (m, k, width) = fields(words[0]);
    (0..k).map(move |i| {
        let at = HEADER + i * (m + width);
        let lines = read(words, at, m);
        let count = read(words, at + m, width) as u32 + 1;
        (lines, count)
    })
}

/// SplitMix64 finaliser, a bijection.
pub(crate) fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Line count, class count and size width of a header.
fn fields(header: u64) -> (usize, usize, usize) {
    let field = |i: usize| (header >> (8 * i) & 0xff) as usize;
    (field(0), field(1), field(2))
}

fn word_count(header: u64) -> usize {
    let (m, k, width) = fields(header);
    (HEADER + k * (m + width)).div_ceil(64)
}

/// The bits needed for class sizes up to `largest`, stored minus one.
pub(crate) fn width(largest: u32) -> usize {
    (u32::BITS - (largest - 1).leading_zeros()) as usize
}

/// Writes a shape over `m` lines into `words`: a header, then per class its
/// lines and its size minus one, in `width` bits. The classes must be sorted
/// by lines, without duplicates; there must be at most 128 lines and classes.
pub(crate) fn encode(
    m: usize,
    width: usize,
    classes: impl ExactSizeIterator<Item = (Lines, u32)>,
    words: &mut Vec<u64>,
) {
    let k = classes.len();
    words.clear();
    words.resize((HEADER + k * (m + width)).div_ceil(64), 0);
    words[0] = (m | k << 8 | width << 16) as u64;
    let mut at = HEADER;
    for (lines, count) in classes {
        write(words, at, m, lines);
        write(words, at + m, width, u128::from(count - 1));
        at += m + width;
    }
}

fn write(words: &mut [u64], mut at: usize, mut bits: usize, mut value: u128) {
    while bits > 0 {
        let chunk = (64 - at % 64).min(bits);
        words[at / 64] |= (value as u64 & low_bits(chunk)) << (at % 64);
        value = value.checked_shr(chunk as u32).unwrap_or(0);
        at += chunk;
        bits -= chunk;
    }
}

fn read(words: &[u64], mut at: usize, bits: usize) -> u128 {
    let (mut value, mut done) = (0u128, 0);
    while done < bits {
        let chunk = (64 - at % 64).min(bits - done);
        value |= u128::from(words[at / 64] >> (at % 64) & low_bits(chunk)) << done;
        at += chunk;
        done += chunk;
    }
    value
}

fn low_bits(bits: usize) -> u64 {
    u64::MAX.checked_shr(64 - bits as u32).unwrap_or(0)
}

impl PartialEq for Part {
    fn eq(&self, other: &Self) -> bool {
        self.form() == other.form()
    }
}

impl Eq for Part {}

impl Hash for Part {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.form().hash(state);
    }
}

impl PartialOrd for Part {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Part {
    fn cmp(&self, other: &Self) -> Ordering {
        self.form().cmp(&other.form())
    }
}

impl impartial::Component for Part {
    type Key = Fingerprint;

    fn key(&self) -> Fingerprint {
        self.fingerprint()
    }

    fn options(&self) -> Vec<Vec<Self>> {
        let mut options = Vec::new();
        self.visit_options(&mut |option| {
            options.push(option);
            ControlFlow::Continue(())
        });
        options
    }

    fn visit_options(&self, visit: &mut dyn FnMut(Vec<Self>) -> ControlFlow<()>) {
        match self.0 {
            Repr::Grid(grid) => grid.visit_options(None, visit),
            Repr::Wide(grid) => grid.visit_options(None, visit),
            _ => canon::visit_options(&self.shape(), None, visit),
        }
    }

    fn invariant(&self) -> Option<u64> {
        Some(
            self.grid_invariant()
                .unwrap_or_else(|| canon::shape_invariant(&self.shape())),
        )
    }

    fn visit_options_where(
        &self,
        wanted: &dyn Fn(u64) -> bool,
        visit: &mut dyn FnMut(Vec<Self>) -> ControlFlow<()>,
    ) {
        match self.0 {
            Repr::Grid(grid) => grid.visit_options(Some(wanted), visit),
            Repr::Wide(grid) => grid.visit_options(Some(wanted), visit),
            _ => canon::visit_options(&self.shape(), Some(wanted), visit),
        }
    }

    fn weight(&self) -> usize {
        self.node_count() as usize
    }

    fn known_nimber(&self) -> Option<usize> {
        // A single line is a Nim heap.
        self.heap_size().map(|size| size as usize)
    }

    fn nimber_bound(&self) -> usize {
        // Every move takes a node, so no play lasts longer than the node
        // count, and a nimber never exceeds the length of the longest play.
        usize::try_from(self.node_count()).unwrap_or(usize::MAX)
    }

    fn is_zero_by_symmetry(&self) -> bool {
        // A mirror strategy pairs every node with another one.
        self.node_count().is_multiple_of(2) && symmetry::has_mirror(&self.shape())
    }
}

impl fmt::Debug for Part {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // One row per line, one column per class, with the class size below.
        let classes = self.classes();
        let mut list = f.debug_list();
        for line in 0..self.line_count() {
            let row: String = classes
                .iter()
                .map(|&(lines, _)| if lines >> line & 1 == 1 { '#' } else { '.' })
                .collect();
            list.entry(&row);
        }
        if classes.iter().any(|&(_, count)| count > 1) {
            let sizes: Vec<u32> = classes.iter().map(|&(_, count)| count).collect();
            list.entry(&sizes);
        }
        list.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(m: usize, classes: &[(Lines, u32)]) -> Part {
        let largest = classes.iter().map(|&(_, count)| count).max().unwrap();
        let mut words = Vec::new();
        encode(m, width(largest), classes.iter().copied(), &mut words);
        Part::from_encoded(&words)
    }

    #[test]
    fn packing_round_trips() {
        for m in [6, 7, 63, 64, 65, 100, 128] {
            for counts in [[1, 1, 1], [1, 5, 2], [7, 1_000_000, 3]] {
                // Sorted by lines, as canonical parts are.
                let classes: Vec<(Lines, u32)> = (0..3)
                    .rev()
                    .map(|i| (1 << i | 1 << (m - 1 - i), counts[i]))
                    .collect();
                let part = part(m, &classes);
                assert_eq!(part.line_count(), m);
                assert_eq!(part.classes(), classes);
                let Form::Encoded(words) = part.form() else {
                    unreachable!()
                };
                assert_eq!(matches!(part.0, Repr::Inline(_)), words.len() <= INLINE);
            }
        }
    }

    #[test]
    fn fingerprints_differ() {
        let mut seen = std::collections::HashSet::new();
        for a in 1..40 {
            for b in 1..40 {
                let part = part(2, &[(0b01, a), (0b10, b)]);
                assert!(seen.insert(part.fingerprint()));
            }
        }
    }

    #[test]
    fn heaps() {
        let heap = Part::heap(5);
        assert_eq!(heap.line_count(), 1);
        assert_eq!(heap.node_count(), 5);
        assert_eq!(heap.lines(), vec![0b11111]);
        assert!(matches!(heap.form(), Form::Encoded(words) if words.len() == 1));
    }
}
