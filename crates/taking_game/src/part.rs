use std::fmt;

use crate::{Nodes, canon, symmetry};

/// A connected taking game in canonical form, used as an evaluator cache key.
///
/// It is stored compactly: a header word holding the node count `n` and the
/// line count, followed by the lines as consecutive `n`-bit fields.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Part(Box<[u64]>);

impl Part {
    pub(crate) fn pack(n: usize, lines: &[Nodes]) -> Self {
        let mut words = vec![0u64; 1 + (n * lines.len()).div_ceil(64)];
        words[0] = n as u64 | (lines.len() as u64) << 8;
        for (i, &line) in lines.iter().enumerate() {
            let (mut line, mut at, mut left) = (line, 64 + i * n, n);
            while left > 0 {
                let bits = (64 - at % 64).min(left);
                words[at / 64] |= (line as u64 & low_bits(bits)) << (at % 64);
                line >>= bits;
                at += bits;
                left -= bits;
            }
        }
        Self(words.into())
    }

    /// The packed representation, e.g. for persisting an evaluator cache.
    pub fn words(&self) -> &[u64] {
        &self.0
    }

    /// Restores a part from [`Part::words`], checking the header.
    pub fn from_words(words: &[u64]) -> Option<Self> {
        let header = *words.first()?;
        let (n, lines) = ((header & 0xff) as usize, (header >> 8) as usize);
        let valid = (1..=crate::MAX_NODES).contains(&n)
            && lines > 0
            && words.len() == 1 + (n * lines).div_ceil(64);
        valid.then(|| Self(words.into()))
    }

    pub fn node_count(&self) -> usize {
        (self.0[0] & 0xff) as usize
    }

    pub fn line_count(&self) -> usize {
        (self.0[0] >> 8) as usize
    }

    /// The lines over nodes `0..node_count()`.
    pub fn lines(&self) -> Vec<Nodes> {
        let n = self.node_count();
        (0..self.line_count())
            .map(|i| {
                let (mut line, mut at, mut done) = (0 as Nodes, 64 + i * n, 0);
                while done < n {
                    let bits = (64 - at % 64).min(n - done);
                    line |= ((self.0[at / 64] >> (at % 64) & low_bits(bits)) as Nodes) << done;
                    at += bits;
                    done += bits;
                }
                line
            })
            .collect()
    }
}

fn low_bits(bits: usize) -> u64 {
    if bits >= 64 { u64::MAX } else { (1 << bits) - 1 }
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
                .map(|i| first_nodes(n) & (0x9e37_79b9_7f4a_7c15_f39c_c060_5ced_c834u128).rotate_left(i * 13))
                .collect();
            let part = Part::pack(n, &lines);
            assert_eq!(part.node_count(), n);
            assert_eq!(part.lines(), lines);
            assert_eq!(Part::from_words(part.words()), Some(part));
        }
        assert_eq!(Part::from_words(&[]), None);
        assert_eq!(Part::from_words(&[3 | 2 << 8]), None);
    }
}
