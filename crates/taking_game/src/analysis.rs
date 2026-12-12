//! Move evaluation for bots, hints and interactive analysis.

use std::sync::atomic::AtomicBool;

use impartial::Cancelled;

use crate::{Evaluator, Nodes, Position};

/// The nimber of a position and of the position after each of its moves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Analysis {
    pub nimber: usize,
    /// One move per class of interchangeable moves, with the nimber it leaves.
    /// Winning moves (leaving nimber zero) come first, then by size.
    pub moves: Vec<(Nodes, usize)>,
}

impl Analysis {
    pub fn winning_moves(&self) -> impl Iterator<Item = Nodes> + '_ {
        self.moves
            .iter()
            .take_while(|(_, nimber)| *nimber == 0)
            .map(|&(take, _)| take)
    }
}

/// The nimber of `position`.
pub fn nimber(
    evaluator: &Evaluator,
    position: &Position,
    cancel: &AtomicBool,
) -> Result<usize, Cancelled> {
    evaluator.try_nimber(&position.parts(), cancel)
}

/// Evaluates `position` and all of its moves.
pub fn analyse(
    evaluator: &Evaluator,
    position: &Position,
    cancel: &AtomicBool,
) -> Result<Analysis, Cancelled> {
    // Solving the position first fills the cache for almost all moves.
    let nimber = nimber(evaluator, position, cancel)?;
    let mut moves = position
        .moves()
        .into_iter()
        .map(|take| Ok((take, self::nimber(evaluator, &position.play(take), cancel)?)))
        .collect::<Result<Vec<_>, _>>()?;
    moves.sort_by_key(|&(take, nimber)| (nimber != 0, take.count_ones(), take));
    Ok(Analysis { nimber, moves })
}

/// A move leaving nimber zero, if there is one.
///
/// Unlike [`analyse`], this never computes a nimber: it only asks whether
/// positions are zero, which usually needs a small part of the game tree.
pub fn winning_move(
    evaluator: &Evaluator,
    position: &Position,
    cancel: &AtomicBool,
) -> Result<Option<Nodes>, Cancelled> {
    if evaluator.try_has_nimber(&position.parts(), 0, cancel)? {
        return Ok(None);
    }
    // Deciding the position usually cached the zero option it found.
    let moves = position.moves();
    let after = |take: Nodes| position.play(take).parts();
    for &take in &moves {
        if evaluator.cached_nimber(&after(take)) == Some(0) {
            return Ok(Some(take));
        }
    }
    for &take in &moves {
        if evaluator.try_has_nimber(&after(take), 0, cancel)? {
            return Ok(Some(take));
        }
    }
    unreachable!("a position with nonzero nimber has a move to zero")
}

/// The move a bot plays: a winning move if there is one, otherwise the
/// smallest move, which keeps the most options open for an opponent mistake.
pub fn bot_move(
    evaluator: &Evaluator,
    position: &Position,
    cancel: &AtomicBool,
) -> Result<Option<Nodes>, Cancelled> {
    Ok(winning_move(evaluator, position, cancel)?.or_else(|| {
        position
            .moves()
            .into_iter()
            .min_by_key(|take| (take.count_ones(), *take))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Builder;

    #[test]
    fn heap_analysis() {
        let evaluator = Evaluator::with_threads(1);
        let cancel = AtomicBool::new(false);
        let position = Builder::heap(3).sum(&Builder::heap(1)).build();
        let analysis = analyse(&evaluator, &position, &cancel).unwrap();
        assert_eq!(analysis.nimber, 3 ^ 1);
        let winning: Vec<_> = analysis.winning_moves().collect();
        assert_eq!(winning, vec![0b0011]); // leave heaps 1 and 1
        assert_eq!(
            winning_move(&evaluator, &position, &cancel).unwrap(),
            Some(0b0011)
        );
    }

    #[test]
    fn losing_positions_have_no_winning_move() {
        let evaluator = Evaluator::with_threads(2);
        let cancel = AtomicBool::new(false);
        let position = Builder::rect(3, 3).build();
        assert_eq!(winning_move(&evaluator, &position, &cancel).unwrap(), None);
        let take = bot_move(&evaluator, &position, &cancel).unwrap().unwrap();
        assert_eq!(take.count_ones(), 1);
    }
}
