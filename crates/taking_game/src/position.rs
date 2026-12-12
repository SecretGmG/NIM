use std::fmt;

use crate::{Nodes, Part, canon, nodes_iter};

/// A labelled taking-game position: a set of lines over nodes `0..128`.
///
/// Positions are kept reduced: there are no empty lines and no line is
/// contained in another one (taking from a sub-line is also a move on the
/// larger line, so contained lines add nothing). Nodes covered by no line are
/// not part of the game.
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub struct Position {
    lines: Vec<Nodes>,
}

impl Position {
    pub fn new(lines: impl IntoIterator<Item = Nodes>) -> Self {
        Self {
            lines: reduce(lines.into_iter().collect()),
        }
    }

    /// A position from lines given as lists of node indices.
    pub fn from_lines<L: IntoIterator<Item = usize>>(lines: impl IntoIterator<Item = L>) -> Self {
        Self::new(lines.into_iter().map(crate::nodes_from))
    }

    pub fn lines(&self) -> &[Nodes] {
        &self.lines
    }

    /// All nodes still in play.
    pub fn nodes(&self) -> Nodes {
        self.lines.iter().fold(0, |nodes, line| nodes | line)
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Whether removing `take` is a legal move.
    pub fn is_move(&self, take: Nodes) -> bool {
        take != 0 && self.lines.iter().any(|&line| take & !line == 0)
    }

    /// The position after removing `take`.
    pub fn play(&self, take: Nodes) -> Self {
        Self {
            lines: reduce(self.lines.iter().map(|line| line & !take).collect()),
        }
    }

    /// One move from every class of interchangeable moves.
    ///
    /// Nodes on exactly the same lines ("twins") are interchangeable, so
    /// taking some number of them is the same move whichever ones are taken.
    pub fn moves(&self) -> Vec<Nodes> {
        canon::moves(self.nodes(), &self.lines)
    }

    /// The independent parts of this position in normal form, with equal pairs
    /// cancelled. Its nimber is the XOR of the parts' nimbers.
    pub fn parts(&self) -> Vec<Part> {
        canon::parts(&self.lines, true)
    }
}

/// Removes empty lines and lines contained in other lines.
pub(crate) fn reduce(mut lines: Vec<Nodes>) -> Vec<Nodes> {
    lines.sort_unstable_by_key(|line| std::cmp::Reverse((line.count_ones(), *line)));
    let mut kept = 0;
    for i in 0..lines.len() {
        let line = lines[i];
        if line != 0 && lines[..kept].iter().all(|&big| line & !big != 0) {
            lines[kept] = line;
            kept += 1;
        }
    }
    lines.truncate(kept);
    lines
}

impl fmt::Debug for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(
                self.lines
                    .iter()
                    .map(|&line| nodes_iter(line).collect::<Vec<_>>()),
            )
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduction() {
        let position =
            Position::from_lines([vec![0, 1], vec![0, 1, 2], vec![], vec![2, 3], vec![3, 2]]);
        assert_eq!(position.lines(), &[0b111, 0b1100]);
    }

    #[test]
    fn moves_and_play() {
        let position = Position::from_lines([vec![0, 1, 2], vec![2, 3]]);
        assert!(position.is_move(0b011));
        assert!(!position.is_move(0b1001));
        assert!(!position.is_move(0));
        assert_eq!(position.play(0b100).lines(), &[0b11, 0b1000]);
        // Nodes 0 and 1 are twins: taking one, two, or either with node 2.
        // Line {2, 3}: take 2, 3 or both.
        assert_eq!(position.moves().len(), 2 * 3 - 1 + 3 - 1);
    }
}
