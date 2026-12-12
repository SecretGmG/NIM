//! For every opening of an n×n board (take k cells of row 0), every winning
//! reply, described up to the symmetries left after the opening.
use std::collections::BTreeMap;
use std::time::Instant;
use taking_game::{Builder, Evaluator, Nodes, nodes_iter};

fn main() {
    let n: usize = std::env::args().nth(1).unwrap().parse().unwrap();
    let evaluator = Evaluator::new();
    let start = Instant::now();
    let board = Builder::rect(n, n).build();
    let zero = evaluator.has_nimber(&board.parts(), 0);
    println!(
        "{n}x{n} zero: {zero} ({:.1}s)",
        start.elapsed().as_secs_f64()
    );
    let cell = |r: usize, c: usize| (1 as Nodes) << (r * n + c);
    for k in 1..=n {
        let opening: Nodes = (0..k).map(|c| cell(0, c)).sum();
        let after = board.play(opening);
        let mut wins: BTreeMap<String, usize> = BTreeMap::new();
        let mut total = 0;
        for reply in after.moves() {
            total += 1;
            if !evaluator.has_nimber(&after.play(reply).parts(), 0) {
                continue;
            }
            let cells: Vec<(usize, usize)> = nodes_iter(reply).map(|i| (i / n, i % n)).collect();
            let same_row = cells.iter().all(|&(r, _)| r == cells[0].0);
            let desc = if same_row && cells.len() > 1 || same_row && cells[0].0 == 0 {
                let r = cells[0].0;
                let a = cells.iter().filter(|&&(_, c)| c < k).count();
                let b = cells.len() - a;
                if r == 0 {
                    format!("row 0 (opened): take {b} of its {}", n - k)
                } else {
                    format!("other row: take {a} under the hole + {b} elsewhere")
                }
            } else {
                let c = cells[0].1;
                let top = cells.iter().any(|&(r, _)| r == 0);
                let rest = cells.len() - top as usize;
                if c < k {
                    format!("column under the hole: take {rest} of {}", n - 1)
                } else {
                    format!(
                        "column through a survivor: take {rest} of {}{}",
                        n - 1,
                        if top { " + the survivor" } else { "" }
                    )
                }
            };
            *wins.entry(desc).or_default() += 1;
        }
        let count: usize = wins.values().sum();
        println!("k={k}: {count} winning of {total} labelled replies");
        for (desc, c) in wins {
            println!("    {c:5}  {desc}");
        }
    }
    println!("done in {:.1}s", start.elapsed().as_secs_f64());
}
