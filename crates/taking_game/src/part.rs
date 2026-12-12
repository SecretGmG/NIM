use std::{
    cmp::Ordering,
    fmt,
    hash::{Hash, Hasher},
    ops::ControlFlow,
};

use crate::{
    Lines, Nodes,
    canon::{self, Class, Shape},
    symmetry,
};

/// A connected taking game in canonical form, used as an evaluator cache key.
///
/// Nodes on exactly the same lines ("twins") are interchangeable, so a part is
/// stored as its classes of twins: the lines through each class and its size.
/// The words are a header (line count, class count, size width) followed by
/// one bit field per class, ordered canonically. Parts of up to three words,
/// which is most of them, are stored inline without a heap allocation.
#[derive(Clone)]
pub struct Part(Repr);

#[derive(Clone)]
enum Repr {
    Inline([u64; INLINE]),
    Heap(Box<[u64]>),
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
            Self(Repr::Heap(words.into()))
        }
    }

    /// The packed canonical form.
    pub fn words(&self) -> &[u64] {
        match &self.0 {
            Repr::Inline(words) => &words[..word_count(words[0])],
            Repr::Heap(words) => words,
        }
    }

    /// The 128-bit fingerprint the evaluator caches this part under.
    pub fn fingerprint(&self) -> Fingerprint {
        let words = self.words();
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
        fields(self.words()[0]).0
    }

    /// The number of twin classes.
    pub fn class_count(&self) -> usize {
        fields(self.words()[0]).1
    }

    /// The number of nodes.
    pub fn node_count(&self) -> u64 {
        self.classes().map(|(_, count)| u64::from(count)).sum()
    }

    /// The twin classes: the lines through each class and its size.
    pub fn classes(&self) -> impl Iterator<Item = (Lines, u32)> + '_ {
        let words = self.words();
        let (m, k, width) = fields(words[0]);
        (0..k).map(move |i| {
            let at = HEADER + i * (m + width);
            let lines = read(words, at, m);
            let count = read(words, at + m, width) as u32 + 1;
            (lines, count)
        })
    }

    pub(crate) fn shape(&self) -> Shape {
        Shape {
            lines: self.line_count(),
            classes: self
                .classes()
                .map(|(lines, count)| Class { lines, count })
                .collect(),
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

/// SplitMix64 finaliser, a bijection.
fn mix(mut x: u64) -> u64 {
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
        self.words() == other.words()
    }
}

impl Eq for Part {}

impl Hash for Part {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.words().hash(state);
    }
}

impl PartialOrd for Part {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Part {
    fn cmp(&self, other: &Self) -> Ordering {
        self.words().cmp(other.words())
    }
}

impl impartial::Component for Part {
    type Key = Fingerprint;

    fn key(&self) -> Fingerprint {
        self.fingerprint()
    }

    fn options(&self) -> Vec<Vec<Self>> {
        canon::options(&self.shape())
    }

    fn visit_options(&self, visit: &mut dyn FnMut(Vec<Self>) -> ControlFlow<()>) {
        canon::visit_options(&self.shape(), None, visit);
    }

    fn invariant(&self) -> Option<u64> {
        Some(canon::shape_invariant(&self.shape()))
    }

    fn visit_options_where(
        &self,
        wanted: &dyn Fn(u64) -> bool,
        visit: &mut dyn FnMut(Vec<Self>) -> ControlFlow<()>,
    ) {
        canon::visit_options(&self.shape(), Some(wanted), visit);
    }

    fn weight(&self) -> usize {
        self.node_count() as usize
    }

    fn known_nimber(&self) -> Option<usize> {
        // A single line is a Nim heap.
        (self.line_count() == 1).then(|| self.node_count() as usize)
    }

    fn is_zero_by_symmetry(&self) -> bool {
        symmetry::has_mirror(&self.shape())
    }
}

impl fmt::Debug for Part {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // One row per line, one column per class, with the class size below.
        let classes: Vec<_> = self.classes().collect();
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
                assert_eq!(part.classes().collect::<Vec<_>>(), classes);
                assert_eq!(
                    matches!(part.0, Repr::Inline(_)),
                    part.words().len() <= INLINE
                );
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
        assert_eq!(heap.words().len(), 1);
    }
}
