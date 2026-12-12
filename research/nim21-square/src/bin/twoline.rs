//! Odd squares with all holes in two lines. Perpendicular: row 0 loses `a`
//! cells off column 0, column 0 loses `b` cells off row 0, and the crossing
//! (0,0) is a hole when x = 1. Parallel: rows 0 and 1 lose `p` common columns,
//! and `q`, `s` private ones.
use taking_game::{Evaluator, Nodes, Position};

fn main() {
    let n: usize = std::env::args().nth(1).unwrap().parse().unwrap();
    let eval = Evaluator::new();
    // Rows and columns of an 8x8 bit matrix (row r in byte r) as a position.
    let position = |b: u64| {
        let rows = (0..8).map(|r| Nodes::from(b & (0xff << (8 * r))));
        let cols = (0..8).map(|c| Nodes::from(b & (0x0101_0101_0101_0101 << c)));
        Position::new(rows.chain(cols).filter(|&l| l != 0))
    };
    let full: u64 = (0..n).fold(0, |b, r| b | ((1u64 << n) - 1) << (8 * r));
    let cell = |r: usize, c: usize| 1u64 << (8 * r + c);
    println!("{n}x{n} perpendicular (a, b, x) that are P:");
    for x in 0..2 {
        let mut line = format!("  x={x}:");
        for a in 0..n {
            for b in a..n {
                let mut h = if x == 1 { cell(0, 0) } else { 0 };
                for c in 1..=a {
                    h |= cell(0, c);
                }
                for r in 1..=b {
                    h |= cell(r, 0);
                }
                if eval.has_nimber(&position(full & !h).parts(), 0) {
                    line += &format!(" ({a},{b})");
                }
            }
        }
        println!("{line}");
    }
    println!("{n}x{n} parallel (p common, q, s private) that are P:");
    let mut line = String::from(" ");
    for p in 0..=n {
        for q in 0..=n - p {
            for s in q..=n - p - q {
                let mut h = 0;
                for c in 0..p {
                    h |= cell(0, c) | cell(1, c);
                }
                for c in p..p + q {
                    h |= cell(0, c);
                }
                for c in p + q..p + q + s {
                    h |= cell(1, c);
                }
                if eval.has_nimber(&position(full & !h).parts(), 0) {
                    line += &format!(" ({p},{q},{s})");
                }
            }
        }
    }
    println!("{line}");
}
