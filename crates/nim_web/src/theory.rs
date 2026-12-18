//! Bindings for section 2: Impartial games and the addition rule.
//!
//! The section's figures use the shared solver (`nimber`, `analyse`,
//! `parts`). The one binding here computes a nimber the slow way, straight
//! from the mex rule, so a figure can check the addition rule against a
//! number that was not itself computed with it.

use std::collections::HashMap;

use taking_game::{Nodes, Position};
use wasm_bindgen::prelude::*;

use crate::board::{Board, fail};

/// Boards up to this many nodes: at most 2^16 positions, instant.
const MAX_DEFINITION_NODES: u32 = 16;

/// The nimber of `board` from the definition alone: the smallest number that
/// is not the nimber of any position one move away, worked out for every
/// position the board can reach. Unlike `nimber`, it never splits the board
/// into pieces, so it does not use the addition rule. Throws for boards of
/// more than 16 nodes.
#[wasm_bindgen(js_name = nimberByDefinition)]
pub fn nimber_by_definition(board: &Board) -> Result<u32, JsError> {
    let position = board.position();
    if position.nodes().count_ones() > MAX_DEFINITION_NODES {
        return Err(fail(&format!(
            "nimberByDefinition takes boards of at most {MAX_DEFINITION_NODES} nodes"
        )));
    }
    Ok(mex_nimber(position, &mut HashMap::new()))
}

/// The mex rule, remembering each position by the nodes left (every position
/// reached from one board is determined by them).
fn mex_nimber(position: &Position, seen: &mut HashMap<Nodes, u32>) -> u32 {
    if let Some(&nimber) = seen.get(&position.nodes()) {
        return nimber;
    }
    // One move per class of interchangeable moves: the others leave
    // positions with the same nimber.
    let mut reached: Vec<u32> = position
        .moves()
        .into_iter()
        .map(|take| mex_nimber(&position.play(take), seen))
        .collect();
    reached.sort_unstable();
    reached.dedup();
    let nimber = reached
        .iter()
        .enumerate()
        .find(|&(i, &n)| i as u32 != n)
        .map_or(reached.len() as u32, |(i, _)| i as u32);
    seen.insert(position.nodes(), nimber);
    nimber
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solver::{analyse, nimber, parts};

    fn heaps(sizes: &[u32]) -> Board {
        Board::heaps(sizes.to_vec()).unwrap()
    }

    #[test]
    fn definition_agrees_with_the_solver() {
        for board in [
            heaps(&[1]),
            heaps(&[5]),
            heaps(&[3, 4, 5]),
            Board::rect(2, 2).unwrap(),
            Board::rect(2, 3).unwrap(),
            Board::rect(3, 3).unwrap(),
            Board::rect(3, 4).unwrap(),
            Board::triangle(3).unwrap(),
            Board::kayles(7).unwrap(),
        ] {
            assert_eq!(nimber_by_definition(&board).unwrap(), nimber(&board));
        }
    }

    #[test]
    fn heaps_have_their_size() {
        for n in 0..=10 {
            assert_eq!(nimber_by_definition(&heaps(&[n])).unwrap(), n);
        }
    }

    /// The facts the section's text states.
    #[test]
    fn facts_in_the_text() {
        // One dot wins, two separate dots lose, a dot and a pair win.
        assert_eq!(nimber(&heaps(&[1])), 1);
        assert_eq!(nimber_by_definition(&heaps(&[1, 1])).unwrap(), 0);
        assert_ne!(nimber_by_definition(&heaps(&[1, 2])).unwrap(), 0);
        // The 2×2 grid is a loss.
        assert_eq!(nimber(&Board::rect(2, 2).unwrap()), 0);
        // The 2×3 grid is ∗1 and can move to ∗0, ∗3, ∗4 and ∗5.
        let grid = Board::rect(2, 3).unwrap();
        let analysis = analyse(&grid);
        assert_eq!(analysis.nimber, 1);
        let mut reached: Vec<u32> = analysis.moves.iter().map(|m| m.nimber.unwrap()).collect();
        reached.sort_unstable();
        reached.dedup();
        assert_eq!(reached, vec![0, 3, 4, 5]);
        // Heaps 3, 4, 5: XOR 2; taking 2 from the heap of 3 leaves XOR 0.
        assert_eq!(3 ^ 4 ^ 5, 2);
        let after = heaps(&[3, 4, 5]).play(vec![1, 2]).unwrap();
        assert_eq!(nimber_by_definition(&after).unwrap(), 0);
        // The pieces of the sum game.
        assert_eq!(nimber(&Board::triangle(3).unwrap()), 2);
        let parts = parts(&after);
        assert_eq!(
            parts.iter().map(|p| p.nimber).collect::<Vec<_>>(),
            [1, 4, 5]
        );
    }

    #[test]
    #[should_panic(expected = "at most 16")]
    fn large_boards_are_refused() {
        let _ = nimber_by_definition(&Board::rect(4, 5).unwrap());
    }
}
