//! The solver: one evaluator for the whole page, so all figures share its
//! cache. Calls are synchronous and run on the caller's thread.

use std::sync::atomic::AtomicBool;

use taking_game::{Evaluator, Nodes, Position, analysis};
use wasm_bindgen::prelude::*;

use crate::board::{Board, Move, to_labels};

thread_local! {
    static EVALUATOR: Evaluator = Evaluator::with_threads(1);
}

/// Runs `f` with the page's evaluator. Use it from other binding modules.
pub(crate) fn with_evaluator<R>(f: impl FnOnce(&Evaluator) -> R) -> R {
    EVALUATOR.with(f)
}

/// Never set: page computations are not cancelled.
static RUN: AtomicBool = AtomicBool::new(false);

fn uncancelled<T>(result: Result<T, impartial::Cancelled>) -> T {
    result.expect("page computations are never cancelled")
}

/// The nimber of a position and of every move.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug)]
pub struct Analysis {
    /// The nimber of the position: 0 means the player to move loses.
    pub nimber: u32,
    /// One move per class of interchangeable moves with the nimber it
    /// leaves. Winning moves (leaving 0) come first, then smaller moves.
    pub moves: Vec<Move>,
}

/// One independent part of a position.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartInfo {
    /// The labels of its nodes, in increasing order.
    pub nodes: Vec<u32>,
    /// Its nimber on its own.
    pub nimber: u32,
}

/// What the shared cache holds.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug)]
pub struct Stats {
    /// Parts with a known nimber.
    pub cached: u32,
    /// Questions "does this part have nimber t?" that needed a search.
    pub searched: u32,
    /// Parts shown to be 0 by a mirror strategy.
    pub symmetric: u32,
}

/// The nimber of `board`: 0 means the player to move loses with best play.
#[wasm_bindgen]
pub fn nimber(board: &Board) -> u32 {
    position_nimber(board.position())
}

pub(crate) fn position_nimber(position: &Position) -> u32 {
    with_evaluator(|e| uncancelled(analysis::nimber(e, position, &RUN))) as u32
}

/// Whether the player to move loses with best play (the nimber is 0).
/// Usually much cheaper than [`nimber`].
#[wasm_bindgen(js_name = isLosing)]
pub fn is_losing(board: &Board) -> bool {
    with_evaluator(|e| e.has_nimber(&board.position().parts(), 0))
}

/// A move that leaves nimber 0, or `undefined` if there is none.
#[wasm_bindgen(js_name = winningMove)]
pub fn winning_move(board: &Board) -> Option<Vec<u32>> {
    with_evaluator(|e| uncancelled(analysis::winning_move(e, board.position(), &RUN)))
        .map(to_labels)
}

/// The bot's move: a winning move if there is one, otherwise the smallest
/// move, hoping for a mistake. `undefined` when the game is over.
#[wasm_bindgen(js_name = botMove)]
pub fn bot_move(board: &Board) -> Option<Vec<u32>> {
    with_evaluator(|e| uncancelled(analysis::bot_move(e, board.position(), &RUN))).map(to_labels)
}

/// The nimber of `board` and of every move.
#[wasm_bindgen]
pub fn analyse(board: &Board) -> Analysis {
    let analysis = with_evaluator(|e| uncancelled(analysis::analyse(e, board.position(), &RUN)));
    Analysis {
        nimber: analysis.nimber as u32,
        moves: analysis
            .moves
            .into_iter()
            .map(|(take, nimber)| Move {
                take: to_labels(take),
                nimber: Some(nimber as u32),
            })
            .collect(),
    }
}

/// The independent parts of `board` (nodes linked by lines), each with its
/// own nimber, ordered by their smallest label. The board's nimber is the
/// XOR of theirs.
#[wasm_bindgen]
pub fn parts(board: &Board) -> Vec<PartInfo> {
    let mut parts: Vec<PartInfo> = components(board.position().lines())
        .into_iter()
        .map(|lines| {
            let position = Position::new(lines);
            PartInfo {
                nodes: to_labels(position.nodes()),
                nimber: position_nimber(&position),
            }
        })
        .collect();
    parts.sort_by_key(|part| part.nodes[0]);
    parts
}

/// Groups lines into connected components.
fn components(lines: &[Nodes]) -> Vec<Vec<Nodes>> {
    let mut left = lines.to_vec();
    let mut components = Vec::new();
    while let Some(first) = left.pop() {
        let (mut nodes, mut component) = (first, vec![first]);
        loop {
            let before = component.len();
            left.retain(|&line| {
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

/// What the shared cache holds.
#[wasm_bindgen(js_name = cacheStats)]
pub fn cache_stats() -> Stats {
    let stats = with_evaluator(Evaluator::stats);
    Stats {
        cached: stats.cached as u32,
        searched: stats.searched as u32,
        symmetric: stats.symmetric as u32,
    }
}

/// Forgets everything the solver learned, e.g. to time a cold solve.
#[wasm_bindgen(js_name = clearCache)]
pub fn clear_cache() {
    with_evaluator(Evaluator::clear);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_nimbers() {
        assert_eq!(nimber(&Board::rect(3, 3).unwrap()), 0);
        assert_eq!(nimber(&Board::rect(4, 7).unwrap()), 1);
        assert_eq!(nimber(&Board::triangle(5).unwrap()), 9);
        assert_eq!(nimber(&Board::rect(3, 10).unwrap()), 8);
        assert_eq!(nimber(&Board::heaps(vec![3, 4, 5]).unwrap()), 3 ^ 4 ^ 5);
        assert!(is_losing(&Board::rect(3, 3).unwrap()));
    }

    #[test]
    fn analysis_agrees_with_winning_move() {
        let board = Board::rect(3, 4).unwrap();
        let analysis = analyse(&board);
        assert_eq!(analysis.nimber, nimber(&board));
        for m in &analysis.moves {
            assert_eq!(m.nimber, Some(nimber(&board.play(m.take.clone()).unwrap())));
        }
        let win = winning_move(&board);
        assert_eq!(win.is_some(), analysis.nimber != 0);
        if let Some(win) = win {
            assert_eq!(nimber(&board.play(win).unwrap()), 0);
        }
    }

    #[test]
    fn parts_xor_to_the_nimber() {
        // Taking the middle pin of five Kayles pins leaves two equal rows.
        let board = Board::kayles(5).unwrap().play(vec![2]).unwrap();
        let parts = parts(&board);
        assert_eq!(parts.len(), 2);
        assert_eq!(
            parts[0],
            PartInfo {
                nodes: vec![0, 1],
                nimber: 2
            }
        );
        assert_eq!(
            parts[1],
            PartInfo {
                nodes: vec![3, 4],
                nimber: 2
            }
        );
        assert_eq!(nimber(&board), 0);
    }

    #[test]
    fn bot_finishes_games() {
        for board in [
            Board::heaps(vec![2, 3]).unwrap(),
            Board::triangle(4).unwrap(),
            Board::rect(3, 4).unwrap(),
        ] {
            let mut board = board;
            let mut moves = 0;
            while let Some(take) = bot_move(&board) {
                board = board.play(take).unwrap();
                moves += 1;
            }
            assert!(board.is_over() && moves > 0);
        }
    }

    #[test]
    fn deep_search() {
        // Kayles on 100 pins: the search follows plays about 100 moves deep.
        let board = Board::kayles(100).unwrap();
        assert!(nimber(&board) < 100);
    }
}
