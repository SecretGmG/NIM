use nim21_square::multisets::{Multisets, P};
type Strips = Multisets<8>;
// The certificate needs only these finite tables. Its evaluator uses the
// counts directly, independently of the rank differences in the seed builder.
const GAP: i32 = 10;
const H_START: usize = 12;
const H_PERIOD: usize = 8;
const Z_START: usize = 16;
const Z_PERIOD: usize = 24;
fn fold_period(n: usize, start: usize, period: usize) -> usize {
    if n < start {
        n
    } else {
        start + (n - start) % period
    }
}
fn proposed(seed: &Strips, mut a: [usize; 8]) -> u8 {
    if a[1].saturating_sub(a[2]) > GAP as usize {
        return 2;
    }
    if a[2].saturating_sub(a[1]) > GAP as usize {
        return 4;
    }
    let h = a[1].min(a[2]);
    let shift = h - fold_period(h, H_START, H_PERIOD);
    a[1] -= shift;
    a[2] -= shift;
    a[3] = fold_period(a[3], Z_START, Z_PERIOD);
    seed.state(&a)
}
fn relabel_one(mut a: [usize; 8], from: usize, to: usize) -> [usize; 8] {
    a[from] -= 1;
    if to != 0 {
        a[to] += 1;
    }
    a
}
fn verify_local(seed: &Strips, a: [usize; 8]) {
    let mut flags = 0u8;
    let mut column_to_p = false;
    for t in 1..8 {
        if a[t] == 0 {
            continue;
        }
        for r in 0..3 {
            let cell = 1 << r;
            if t & cell == 0 {
                continue;
            }
            let child = proposed(seed, relabel_one(a, t, t - cell));
            let row_flag = 2 << r;
            if child & P != 0 || child & row_flag != 0 {
                flags |= row_flag;
            }
        }
        // The seven column types are tiny. Explicitly test every strictly
        // smaller subset, including the empty column.
        for u in 0..t {
            if u & t == u && proposed(seed, relabel_one(a, t, u)) & P != 0 {
                column_to_p = true;
            }
        }
    }
    if flags == 0 && !column_to_p {
        flags |= P;
    }
    assert_eq!(proposed(seed, a), flags, "local recurrence mismatch {a:?}");
}
fn seed_table() -> Strips {
    let width = 2 * (H_START + H_PERIOD - 1) + GAP as usize + Z_START + Z_PERIOD - 1 + 3;
    Strips::new(width, 3)
}
fn certificate() {
    let seed = seed_table();
    let mut checked = 0;
    for c in 0..=3 {
        for ac in 0..=3 - c {
            for bc in 0..=3 - c - ac {
                for abc in 0..=3 - c - ac - bc {
                    for h in 0..=H_START + H_PERIOD {
                        for d in -GAP - 2..=GAP + 2 {
                            let x = h + d.max(0) as usize;
                            let y = h + (-d).max(0) as usize;
                            for z in 0..=Z_START + Z_PERIOD {
                                verify_local(&seed, [0, x, y, z, c, ac, bc, abc]);
                                checked += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    for z in 0..Z_START + Z_PERIOD {
        let a = [0, 0, 0, z, 0, 0, 0, 3];
        assert_eq!(proposed(&seed, a) & P != 0, z % 2 == 0);
    }
    println!(
        "Verified {checked} local recurrence instances, covering all widths with at most three cells in row C."
    );
    println!("Two full rows plus exactly three cells in row C is P iff the width is odd.");
}
#[derive(Debug)]
enum Reply {
    Row { row: usize, taken: [usize; 8] },
    Column { from: usize, to: usize },
}
fn winning_reply(seed: &Strips, mut a: [usize; 8]) -> Option<Reply> {
    let v = proposed(seed, a);
    if v & P != 0 {
        return None;
    }
    if let Some(row) = (0..3).find(|&r| v & (2 << r) != 0) {
        let bit = 1 << row;
        let mut taken = [0; 8];
        // At a large imbalance the only winning row is the larger one.
        // Trim its private cells to a still-winning representative first.
        if row < 2 {
            let other = 3 - bit;
            let excess = a[bit]
                .saturating_sub(a[other])
                .saturating_sub(GAP as usize + 2);
            a[bit] -= excess;
            taken[bit] = excess;
        }
        while proposed(seed, a) & P == 0 {
            let (t, child) = (1..8)
                .filter(|&t| a[t] > 0 && t & bit != 0)
                .map(|t| (t, relabel_one(a, t, t - bit)))
                .find(|(_, b)| proposed(seed, *b) & (P | (2 << row)) != 0)
                .expect("a certified row flag must have a witness");
            taken[t] += 1;
            a = child;
        }
        Some(Reply::Row { row, taken })
    } else {
        for t in 1..8 {
            if a[t] == 0 {
                continue;
            }
            for u in 0..t {
                if u & t == u && proposed(seed, relabel_one(a, t, u)) & P != 0 {
                    return Some(Reply::Column { from: t, to: u });
                }
            }
        }
        unreachable!("N with no winning row must have a winning column")
    }
}
const NAMES: [&str; 8] = ["empty", "A", "B", "AB", "C", "AC", "BC", "ABC"];
fn show_move() {
    let counts: Vec<usize> = std::env::args()
        .skip(2)
        .map(|s| s.parse().expect("use nonnegative column counts"))
        .collect();
    assert!(
        counts.len() == 7
            && counts
                .iter()
                .try_fold(0usize, |s, &v| s.checked_add(v))
                .is_some(),
        "supply seven counts with a representable total"
    );
    let mut a = [0; 8];
    a[1..].copy_from_slice(&counts);
    assert!(
        a[4..].iter().sum::<usize>() <= 3,
        "row C must contain at most three cells"
    );
    match winning_reply(&seed_table(), a) {
        None => println!("P. No winning move."),
        Some(Reply::Column { from, to }) => {
            println!("In one {} column, take {}.", NAMES[from], NAMES[from ^ to])
        }
        Some(Reply::Row { row, taken }) => {
            let parts: Vec<_> = (1..8)
                .filter(|&t| taken[t] > 0)
                .map(|t| format!("{} of type {}", taken[t], NAMES[t]))
                .collect();
            println!(
                "In row {}, take one cell from each of these columns: {}.",
                NAMES[1 << row],
                parts.join(", ")
            );
        }
    }
}
fn main() {
    if std::env::args().nth(1).as_deref() == Some("move") {
        show_move();
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("prove") {
        certificate();
        return;
    }
    let width = std::env::args()
        .nth(1)
        .unwrap_or("25".into())
        .parse()
        .unwrap();
    let limited = std::env::args().nth(2).as_deref() == Some("three-live");
    assert!((1..=if limited { 400 } else { 50 }).contains(&width));
    let strips = Strips::new(width, if limited { 3 } else { width });
    if limited {
        let mut exceptions = Vec::new();
        for n in (3..=width).step_by(2) {
            let mut c = [0; 8];
            c[3] = n - 3;
            c[7] = 3;
            if strips.state(&c) & P == 0 {
                exceptions.push(n);
            }
        }
        println!(
            "{} states, odd widths 3..={width}, exceptions to leave-three: {exceptions:?}",
            strips.len()
        );
        return;
    }
    println!(
        "{} multisets of at most {width} nonempty columns",
        strips.len()
    );
    println!(
        "width | full | winning row deletion sizes (0 denotes full P) | winning column deletion sizes"
    );
    for n in 1..=width {
        let mut row = Vec::new();
        for k in 0..=n {
            let mut c = [0; 8];
            c[7] = n - k;
            c[3] = k;
            if strips.state(&c) & P != 0 {
                row.push(k);
            }
        }
        let mut col = Vec::new();
        for k in 1..=3 {
            let mut c = [0; 8];
            c[7] = n - 1;
            c[7 >> k] += 1;
            if strips.state(&c) & P != 0 {
                col.push(k);
            }
        }
        println!(
            "{n} | {} | {row:?} | {col:?}",
            if row.contains(&0) { "P" } else { "N" }
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use nim21_square::{labelled_nimbers, lines, moves};
    #[test]
    fn certified_replies_reach_labelled_zero() {
        let seed = seed_table();
        let values = labelled_nimbers(3, 4);
        for (board, &g) in values.iter().enumerate() {
            let types: [usize; 4] = std::array::from_fn(|j| {
                (0..3).fold(0, |t, r| t | (((board >> (r * 4 + j)) & 1) << r))
            });
            let mut a = [0; 8];
            for &t in &types {
                a[t] += 1;
            }
            if a[4..].iter().sum::<usize>() > 3 {
                continue;
            }
            let Some(reply) = winning_reply(&seed, a) else {
                assert_eq!(g, 0);
                continue;
            };
            let mut removed = 0;
            match reply {
                Reply::Row { row, mut taken } => {
                    for (j, &t) in types.iter().enumerate() {
                        if taken[t] > 0 {
                            removed |= 1 << (row * 4 + j);
                            taken[t] -= 1;
                        }
                    }
                    assert_eq!(taken, [0; 8]);
                }
                Reply::Column { from, to } => {
                    let j = types.iter().position(|&t| t == from).unwrap();
                    for r in 0..3 {
                        if (from ^ to) & (1 << r) != 0 {
                            removed |= 1 << (r * 4 + j);
                        }
                    }
                }
            }
            assert!(moves(board as u64, &lines(3, 4)).any(|m| m == removed));
            assert_ne!(g, 0);
            assert_eq!(values[board ^ removed as usize], 0);
        }
    }
    #[test]
    fn check_states_and_row_flags() {
        let n = 5;
        let strips = Strips::new(n, n);
        let g = labelled_nimbers(3, n);
        let masks = lines(3, n);
        for (b, &v) in g.iter().enumerate() {
            let mut counts = [0; 8];
            for j in 0..n {
                let t = (0..3).fold(0, |t, r| t | (((b >> (r * n + j)) & 1) << r));
                counts[t] += 1;
            }
            let value = strips.state(&counts);
            assert_eq!(value & P != 0, v == 0);
            for (r, line) in masks[..3].iter().enumerate() {
                assert_eq!(
                    value & (2 << r) != 0,
                    moves(b as u64, std::slice::from_ref(line)).any(|m| g[b ^ (m as usize)] == 0)
                );
            }
        }
    }
}
