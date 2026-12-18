//! Bindings for the play page (`blog/play.html`): the questions its
//! analysis asks that the shared bindings do not answer cheaply, and the
//! presets the shared [`Board`] constructors do not cover.
//!
//! The page runs these in a Web Worker, so a long search never blocks it.

use std::f64::consts::TAU;

use taking_game::{Builder, MAX_NODES, Nodes, Position, nodes_iter};
use wasm_bindgen::prelude::*;

use crate::board::{Board, Move, fail, to_labels, to_nodes};
use crate::solver::with_evaluator;

/// Every move that leaves nimber 0, one per class of interchangeable moves,
/// smallest first. Empty when the player to move loses.
///
/// This asks one yes-or-no question per move ("is the position after it
/// zero?"), which is usually much cheaper than the nimbers that
/// [`analyse`](crate::solver::analyse) computes for every move.
#[wasm_bindgen(js_name = winningMoves)]
pub fn winning_moves(board: &Board) -> Vec<Move> {
    let position = board.position();
    with_evaluator(|e| {
        if e.has_nimber(&position.parts(), 0) {
            return Vec::new();
        }
        let mut moves: Vec<Nodes> = position
            .moves()
            .into_iter()
            .filter(|&take| e.has_nimber(&position.play(take).parts(), 0))
            .collect();
        moves.sort_by_key(|&take| (take.count_ones(), take));
        moves
            .into_iter()
            .map(|take| Move {
                take: to_labels(take),
                nimber: Some(0),
            })
            .collect()
    })
}

/// The move interchangeable with `take` that shares the most dots with
/// `prefer`, found by swapping twins (dots on exactly the same lines).
///
/// The solver names one move per class of interchangeable moves; this
/// turns it into the one closest to what the reader has picked already.
#[wasm_bindgen(js_name = alignMove)]
pub fn align_move(board: &Board, take: Vec<u32>, prefer: Vec<u32>) -> Result<Vec<u32>, JsError> {
    let (take, prefer) = (to_nodes(&take)?, to_nodes(&prefer)?);
    Ok(to_labels(align(
        &twin_classes(board.position()),
        take,
        prefer,
    )))
}

/// The classes of twins of `position`: dots on exactly the same lines.
fn twin_classes(position: &Position) -> Vec<Nodes> {
    let mut classes: Vec<(Vec<usize>, Nodes)> = Vec::new();
    for node in nodes_iter(position.nodes()) {
        let lines: Vec<usize> = (0..position.lines().len())
            .filter(|&i| position.lines()[i] >> node & 1 == 1)
            .collect();
        match classes.iter_mut().find(|(other, _)| *other == lines) {
            Some((_, class)) => *class |= 1 << node,
            None => classes.push((lines, 1 << node)),
        }
    }
    classes.into_iter().map(|(_, class)| class).collect()
}

/// Takes as many dots of each class as `take` does, preferring those in
/// `prefer`, then those of `take`, then the smallest.
fn align(classes: &[Nodes], take: Nodes, prefer: Nodes) -> Nodes {
    let mut aligned: Nodes = 0;
    for &class in classes {
        let mut count = (take & class).count_ones() as usize;
        for pool in [
            class & prefer,
            class & take & !prefer,
            class & !take & !prefer,
        ] {
            for node in nodes_iter(pool).take(count) {
                aligned |= 1 << node;
                count -= 1;
            }
        }
    }
    aligned
}

/// A board from a [`Builder`], with `place(label)` giving where to draw it.
fn built(builder: &Builder, place: impl Fn(usize) -> (f64, f64)) -> Result<Board, JsError> {
    let labels = builder.lines().iter().flatten().max().map_or(0, |&l| l + 1);
    if labels > MAX_NODES {
        return Err(fail(&format!("at most {MAX_NODES} nodes")));
    }
    let lines = builder
        .lines()
        .iter()
        .map(|line| line.iter().fold(0, |nodes: Nodes, &n| nodes | 1 << n))
        .collect();
    Ok(Board::new(lines, place))
}

/// The complete graph on `nodes` dots: every pair of dots is a line. The
/// dots sit on a circle, the first one at the top.
#[wasm_bindgen(js_name = completeGraph)]
pub fn complete_graph(nodes: u32) -> Result<Board, JsError> {
    let n = nodes as usize;
    if n > MAX_NODES {
        return Err(fail(&format!("at most {MAX_NODES} nodes")));
    }
    // Wide enough that the many lines through the middle stay apart.
    let radius = (n as f64 / 3.0).max(1.5);
    built(&Builder::complete_graph(n), |label| {
        let angle = TAU * label as f64 / n.max(1) as f64;
        (radius * angle.sin(), -radius * angle.cos())
    })
}

/// A box of `a × b × c` dots with lines along its three axes, drawn in
/// oblique projection. The dot at `(x, y, z)` has label `x + a * (y + b * z)`.
#[wasm_bindgen]
pub fn cuboid(a: u32, b: u32, c: u32) -> Result<Board, JsError> {
    let (a, b, c) = (a as usize, b as usize, c as usize);
    if a * b * c > MAX_NODES {
        return Err(fail(&format!("at most {MAX_NODES} nodes")));
    }
    let (a1, b1) = (a.max(1), b.max(1));
    built(&Builder::hyper_cuboid(&[a, b, c]), |label| {
        let (x, y, z) = (label % a1, label / a1 % b1, label / (a1 * b1));
        // Dots 1.5 apart within a layer, each layer shifted up and to the
        // right of the one before, so that the layers do not overlap.
        (
            1.5 * x as f64 + 0.6 * z as f64,
            1.5 * y as f64 - 0.45 * z as f64,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solver::{analyse, nimber};

    #[test]
    fn winning_moves_are_the_analysis_zeros() {
        for board in [
            Board::rect(3, 4).unwrap(),
            Board::triangle(4).unwrap(),
            Board::heaps(vec![1, 2, 4]).unwrap(),
            Board::rect(3, 3).unwrap(),
        ] {
            let mut expected: Vec<Vec<u32>> = analyse(&board)
                .moves
                .into_iter()
                .filter(|m| m.nimber == Some(0))
                .map(|m| m.take)
                .collect();
            let mut found: Vec<Vec<u32>> =
                winning_moves(&board).into_iter().map(|m| m.take).collect();
            expected.sort();
            found.sort();
            assert_eq!(found, expected);
        }
        assert!(winning_moves(&Board::rect(3, 3).unwrap()).is_empty());
    }

    #[test]
    fn aligning_keeps_the_move_and_follows_the_preference() {
        // One heap of five: every dot is a twin of every other.
        let board = Board::heaps(vec![5]).unwrap();
        assert_eq!(
            align_move(&board, vec![0, 1], vec![3, 4]).unwrap(),
            vec![3, 4]
        );
        assert_eq!(
            align_move(&board, vec![0, 1, 2], vec![4]).unwrap(),
            vec![0, 1, 4]
        );
        // A 2×2 grid has no twins: nothing can change.
        let grid = Board::rect(2, 2).unwrap();
        assert_eq!(align_move(&grid, vec![0, 1], vec![3]).unwrap(), vec![0, 1]);
        // Aligned moves leave the same nimber.
        let board = Board::rect(3, 4).unwrap();
        for m in board.moves() {
            let aligned = align_move(&board, m.take.clone(), vec![11]).unwrap();
            assert!(board.is_move(aligned.clone()));
            assert_eq!(
                nimber(&board.play(aligned).unwrap()),
                nimber(&board.play(m.take).unwrap())
            );
        }
    }

    #[test]
    fn presets() {
        let k4 = complete_graph(4).unwrap();
        assert_eq!(k4.line_count(), 6);
        assert_eq!(k4.nodes().len(), 4);
        let cube = cuboid(2, 2, 2).unwrap();
        assert_eq!(cube.line_count(), 12);
        assert!(cube.layout().iter().all(|v| v.is_finite()));
    }

    #[test]
    #[should_panic(expected = "at most 128")]
    fn presets_refuse_more_than_128_dots() {
        // On native targets errors panic; in the browser they are thrown.
        let _ = cuboid(6, 6, 4);
    }
}
