use std::fmt;

use crate::{Nodes, canon, symmetry};

/// A connected taking game in canonical form, used as an evaluator cache key.
///
/// A part is stored as a family of equally sized bit sets over a small
/// universe: a header word (universe size, set count, form flag) followed by
/// the sets as consecutive bit fields. In the usual *dual* form the universe
/// is the lines and every set is a node, given by the lines through it; the
/// *primal* form (lines as sets of nodes) is used for parts with more than 128
/// lines.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Part(Box<[u64]>);

const DUAL: u64 = 1 << 63;

impl Part {
    /// A part from its lines over nodes `0..n`.
    pub(crate) fn primal(n: usize, lines: &[Nodes]) -> Self {
        Self::pack(n, lines, 0)
    }

    /// A part from the line sets of its nodes, over lines `0..m`.
    pub(crate) fn dual(m: usize, nodes: &[Nodes]) -> Self {
        Self::pack(m, nodes, DUAL)
    }

    fn pack(universe: usize, sets: &[Nodes], form: u64) -> Self {
        let mut words = vec![0u64; 1 + (universe * sets.len()).div_ceil(64)];
        words[0] = universe as u64 | (sets.len() as u64) << 8 | form;
        for (i, &set) in sets.iter().enumerate() {
            let (mut set, mut at, mut left) = (set, 64 + i * universe, universe);
            while left > 0 {
                let bits = (64 - at % 64).min(left);
                words[at / 64] |= (set as u64 & low_bits(bits)) << (at % 64);
                set >>= bits;
                at += bits;
                left -= bits;
            }
        }
        Self(words.into())
    }

    fn is_dual(&self) -> bool {
        self.0[0] & DUAL != 0
    }

    fn universe(&self) -> usize {
        (self.0[0] & 0xff) as usize
    }

    fn set_count(&self) -> usize {
        ((self.0[0] & !DUAL) >> 8) as usize
    }

    fn sets(&self) -> impl Iterator<Item = Nodes> + '_ {
        let universe = self.universe();
        (0..self.set_count()).map(move |i| {
            let (mut set, mut at, mut done) = (0 as Nodes, 64 + i * universe, 0);
            while done < universe {
                let bits = (64 - at % 64).min(universe - done);
                set |= ((self.0[at / 64] >> (at % 64) & low_bits(bits)) as Nodes) << done;
                at += bits;
                done += bits;
            }
            set
        })
    }

    /// The packed representation, e.g. for persisting an evaluator cache.
    pub fn words(&self) -> &[u64] {
        &self.0
    }

    /// Restores a part from [`Part::words`], checking the header.
    pub fn from_words(words: &[u64]) -> Option<Self> {
        words.first()?;
        let part = Self(words.into());
        let (universe, sets) = (part.universe(), part.set_count());
        let valid = (1..=crate::MAX_NODES).contains(&universe)
            && sets > 0
            && (!part.is_dual() || sets <= crate::MAX_NODES)
            && words.len() == 1 + (universe * sets).div_ceil(64);
        valid.then_some(part)
    }

    pub fn node_count(&self) -> usize {
        if self.is_dual() {
            self.set_count()
        } else {
            self.universe()
        }
    }

    pub fn line_count(&self) -> usize {
        if self.is_dual() {
            self.universe()
        } else {
            self.set_count()
        }
    }

    /// The lines over nodes `0..node_count()`.
    pub fn lines(&self) -> Vec<Nodes> {
        if !self.is_dual() {
            return self.sets().collect();
        }
        let mut lines = vec![0 as Nodes; self.line_count()];
        for (node, set) in self.sets().enumerate() {
            crate::nodes_iter(set).for_each(|line| lines[line] |= 1 << node);
        }
        lines
    }
}

fn low_bits(bits: usize) -> u64 {
    if bits >= 64 {
        u64::MAX
    } else {
        (1 << bits) - 1
    }
}

impl impartial::Component for Part {
    fn options(&self) -> Vec<Vec<Self>> {
        canon::options(self.node_count(), &self.lines())
    }

    fn known_nimber(&self) -> Option<usize> {
        // A single line is a Nim heap.
        (self.line_count() == 1).then(|| self.node_count())
    }

    fn is_zero_by_symmetry(&self) -> bool {
        symmetry::has_mirror(self.node_count(), &self.lines())
    }
}

impl fmt::Debug for Part {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let n = self.node_count();
        f.debug_list()
            .entries(self.lines().into_iter().map(|line| {
                (0..n)
                    .map(|i| if line >> i & 1 == 1 { '#' } else { '.' })
                    .collect::<String>()
            }))
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::first_nodes;

    #[test]
    fn packing_round_trips() {
        for n in [1, 7, 63, 64, 65, 100, 128] {
            let lines: Vec<Nodes> = (0..5)
                .map(|i| {
                    first_nodes(n)
                        & (0x9e37_79b9_7f4a_7c15_f39c_c060_5ced_c834u128).rotate_left(i * 13)
                })
                .collect();
            let part = Part::primal(n, &lines);
            assert_eq!(part.node_count(), n);
            assert_eq!(part.lines(), lines);
            assert_eq!(Part::from_words(part.words()), Some(part));
            // The same family read as nodes over 5 lines.
            let part = Part::dual(5, &lines.iter().map(|l| l & 0b11111).collect::<Vec<_>>());
            assert_eq!(part.node_count(), 5);
            assert_eq!(part.line_count(), 5);
            assert_eq!(Part::from_words(part.words()), Some(part));
        }
        assert_eq!(Part::from_words(&[]), None);
        assert_eq!(Part::from_words(&[3 | 2 << 8]), None);
        let heap = Part::dual(1, &[1, 1, 1]);
        assert_eq!(heap.lines(), vec![0b111]);
    }
}
