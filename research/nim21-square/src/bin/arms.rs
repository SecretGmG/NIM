//! A full m×m core with an extra row of `a` cells over the core's columns,
//! an extra column of `b` cells over its rows, and optionally the corner cell
//! where they meet: which of these are zero?
use std::time::Instant;
use taking_game::{Evaluator, Nodes, Position};

fn main() {
    let m: usize = std::env::args().nth(1).unwrap().parse().unwrap();
    let exact = std::env::var("EXACT").is_ok_and(|v| !v.is_empty());
    let evaluator = Evaluator::new();
    let start = Instant::now();
    let w = m + 1;
    let cell = |r: usize, c: usize| (1 as Nodes) << (r * w + c);
    for corner in [false, true] {
        println!("core {m}x{m}, corner {corner}: rows a = 0..={m}, columns b = 0..={m}");
        for a in 0..=m {
            let mut line = format!("  a={a}: ");
            for b in 0..=m {
                let mut cells: Vec<Nodes> = Vec::new();
                for r in 0..m {
                    for c in 0..m {
                        cells.push(cell(r, c));
                    }
                }
                for c in 0..a {
                    cells.push(cell(m, c));
                }
                for r in 0..b {
                    cells.push(cell(r, m));
                }
                if corner {
                    cells.push(cell(m, m));
                }
                let nodes: Nodes = cells.iter().sum();
                let lines = (0..w).flat_map(|i| {
                    let row: Nodes = (0..w).map(|c| cell(i, c)).sum::<Nodes>() & nodes;
                    let col: Nodes = (0..w).map(|r| cell(r, i)).sum::<Nodes>() & nodes;
                    [row, col]
                });
                let position = Position::new(lines);
                let parts = position.parts();
                let s = if exact {
                    format!("{:3}", evaluator.nimber(&parts))
                } else if evaluator.has_nimber(&parts, 0) {
                    "  P".into()
                } else {
                    "  .".into()
                };
                line += &s;
            }
            println!("{line}");
        }
    }
    eprintln!("{:.1}s", start.elapsed().as_secs_f64());
}
