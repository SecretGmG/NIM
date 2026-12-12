//! Cross-checks the evaluator against exhaustive subset dynamic programming.

use taking_game::{Builder, Evaluator, Nodes, Position};

/// The nimber of the full position, by DP over all subsets of `n <= 20` nodes.
fn brute_force(position: &Position) -> usize {
    let nodes = position.nodes();
    let n = nodes.count_ones() as usize;
    assert!(n <= 20);
    // Compact the node labels to 0..n.
    let labels: Vec<usize> = taking_game::nodes_iter(nodes).collect();
    let lines: Vec<usize> = position
        .lines()
        .iter()
        .map(|&line| {
            labels
                .iter()
                .enumerate()
                .filter(|&(_, &label)| line >> label & 1 == 1)
                .fold(0, |l, (i, _)| l | 1 << i)
        })
        .collect();
    let mut nimbers = vec![0u8; 1 << n];
    for set in 1..1usize << n {
        let mut seen = 0u128;
        for &line in &lines {
            let on_line = set & line;
            let mut take = on_line;
            while take != 0 {
                seen |= 1 << nimbers[set ^ take];
                take = (take - 1) & on_line;
            }
        }
        nimbers[set] = seen.trailing_ones() as u8;
    }
    nimbers[(1 << n) - 1] as usize
}

fn check(evaluators: &[Evaluator], position: &Position) {
    let expected = brute_force(position);
    for evaluator in evaluators {
        assert_eq!(
            evaluator.nimber(&position.parts()),
            expected,
            "{position:?}"
        );
    }
}

fn evaluators() -> Vec<Evaluator> {
    vec![Evaluator::with_threads(1), Evaluator::with_threads(4)]
}

#[test]
fn grids() {
    let evaluators = evaluators();
    for rows in 1..=4 {
        for cols in rows..=20 / rows {
            check(&evaluators, &Builder::rect(rows, cols).build());
        }
    }
}

#[test]
fn shapes() {
    let evaluators = evaluators();
    for side in 1..=5 {
        check(&evaluators, &Builder::triangle(side).build());
    }
    for nodes in 1..=7 {
        check(&evaluators, &Builder::complete_graph(nodes).build());
    }
    for pins in 0..=20 {
        check(&evaluators, &Builder::kayles(pins).build());
    }
    check(&evaluators, &Builder::hyper_cube(3, 2).build());
    check(&evaluators, &Builder::hyper_cuboid(&[2, 2, 3]).build());
    check(&evaluators, &Builder::kayles(6).extrude(2).build());
}

#[test]
fn random_hypergraphs() {
    let evaluators = evaluators();
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut random = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for _ in 0..1500 {
        let n = 2 + random() as usize % 13;
        let lines: Vec<Nodes> = (0..1 + random() % 8)
            .map(|_| {
                // Sparse-ish lines: AND of two random masks.
                (random() & random()) as Nodes & ((1 << n) - 1)
            })
            .collect();
        check(&evaluators, &Position::new(lines));
    }
}

#[test]
fn play_matches_parts() {
    // Playing a move and re-canonicalising agrees with the part options.
    let evaluator = Evaluator::with_threads(2);
    let position = Builder::rect(3, 4).build();
    for take in position.moves() {
        let after = position.play(take);
        assert_eq!(evaluator.nimber(&after.parts()), brute_force(&after));
    }
}

#[test]
fn nimber_questions() {
    // Several questions on one evaluator, so later ones build on what earlier
    // ones cached, including values a position was shown not to have.
    for threads in [1, 4] {
        let evaluator = Evaluator::with_threads(threads);
        let start = Builder::rect(3, 5).build();
        let mut positions = vec![
            start.clone(),
            Builder::triangle(4).build(),
            Builder::kayles(9).sum(&Builder::heap(3)).build(),
            Builder::rect(4, 4).sum(&Builder::kayles(4)).build(),
        ];
        positions.extend(start.moves().into_iter().map(|take| start.play(take)));
        for position in &positions {
            let expected = brute_force(position);
            for target in (0..=expected + 1).rev() {
                assert_eq!(
                    evaluator.has_nimber(&position.parts(), target),
                    target == expected,
                    "{position:?} {target}"
                );
            }
        }
    }
}
