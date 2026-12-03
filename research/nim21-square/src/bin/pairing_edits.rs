//! Distance in individual cell edits to the nearest board with a legal mirror.
use std::env;

fn cross_distance(n: usize, p: usize, q: usize, corner: bool) -> usize {
    assert!(n >= 3 && n % 2 == 1 && p < n && q < n);
    let c = usize::from(corner);
    let holes = p + q + c;
    let clear_both = 2 * n - 1 - holes;
    let align_corner = n + p.abs_diff(q) - c;
    let match_elsewhere = n + holes - 2 * (usize::from(p > 0) + usize::from(q > 0));
    clear_both.min(align_corner).min(match_elsewhere)
}

// Two damaged rows with hole counts a,b and intersection size z.
fn parallel_distance(n: usize, a: usize, b: usize, z: usize) -> usize {
    assert!(n >= 3 && n % 2 == 1 && a <= n && b <= n && z <= a.min(b) && a - z <= n - b);
    let classes = [n - b - (a - z), a - z, b - z, z];
    let mut best_score = 0;
    for i in 0..4 {
        for j in 0..4 {
            if classes[i] == 0 || classes[j] <= usize::from(i == j) {
                continue;
            }
            let diagonal = usize::from(i & 1 != 0) + usize::from(j & 2 != 0);
            let reflected_pair = usize::from(j & 1 != 0 && i & 2 != 0);
            best_score = best_score.max(diagonal + reflected_pair);
        }
    }
    let transpose = n + a + b - 2 * best_score;
    let half_turn = 2 * n - 1 + 2 * a.min(b).saturating_sub(1) - a - b;
    transpose.min(half_turn)
}

// Enumerate every partial matching of the 2n line vertices. Unmatched vertices
// must be inactive. An exchanged row and column cannot retain their common cell.
fn visit_matchings(free: u16, mates: &mut [usize], visit: &mut impl FnMut(&[usize])) {
    if free == 0 {
        visit(mates);
        return;
    }
    let i = free.trailing_zeros() as usize;
    let rest = free ^ (1 << i);
    visit_matchings(rest, mates, visit);
    let mut choices = rest;
    while choices != 0 {
        let j = choices.trailing_zeros() as usize;
        choices &= choices - 1;
        mates[i] = j;
        mates[j] = i;
        visit_matchings(rest ^ (1 << j), mates, visit);
        mates[i] = usize::MAX;
        mates[j] = usize::MAX;
    }
}

fn check_shapes(n: usize) {
    // One representative per arm length. Row and column labels are arbitrary.
    let mut boards = Vec::new();
    let full = (1u64 << (n * n)) - 1;
    for p in 0..n {
        for q in 0..n {
            for corner in [false, true] {
                let row = ((1u64 << p) - 1) << 1;
                let col = (1..=q).fold(0, |s, i| s | (1 << (n * i)));
                let board = full ^ (row | col | u64::from(corner));
                boards.push((
                    board,
                    cross_distance(n, p, q, corner),
                    board.count_ones() as usize,
                ));
            }
        }
    }
    let crosses = boards.len();
    for a in 0..=n {
        for b in 0..=a {
            for z in (a + b).saturating_sub(n)..=b {
                let top = (1u64 << a) - 1;
                let bottom = ((1u64 << z) - 1) | (((1u64 << (b - z)) - 1) << a);
                let board = full ^ (top | bottom << n);
                boards.push((
                    board,
                    parallel_distance(n, a, b, z),
                    board.count_ones() as usize,
                ));
            }
        }
    }
    let mut maps = 0usize;
    let mut least_retained = 0;
    visit_matchings(
        (1 << (2 * n)) - 1,
        &mut vec![usize::MAX; 2 * n],
        &mut |mates| {
            maps += 1;
            let mut orbits = [0u64; 24]; // floor(49/2) at side 7
            let mut count = 0;
            for r in 0..n {
                for c in 0..n {
                    let i = r * n + c;
                    let (a, b) = (mates[r], mates[n + c]);
                    let (next_row, next_col) = if a < n && (n..2 * n).contains(&b) {
                        (a, b - n)
                    } else if b < n && (n..2 * n).contains(&a) {
                        (b, a - n)
                    } else {
                        continue;
                    };
                    let j = next_row * n + next_col;
                    if i < j {
                        orbits[count] = (1 << i) | (1 << j);
                        count += 1;
                    }
                }
            }
            // Prune only against subboards attained by earlier matchings.
            if 2 * count <= least_retained {
                return;
            }
            least_retained = usize::MAX;
            for (board, _, best) in &mut boards {
                let kept = orbits[..count]
                    .iter()
                    .filter(|&&pair| *board & pair == pair)
                    .count();
                *best = (*best).min(board.count_ones() as usize - 2 * kept);
                least_retained = least_retained.min(board.count_ones() as usize - *best);
            }
        },
    );
    for &(board, expected, actual) in &boards {
        assert_eq!(actual, expected, "board {board:x} at side {n}");
    }
    println!(
        "{n}x{n}: {crosses} cross shapes and {} parallel shapes checked over {maps} partial line matchings.",
        boards.len() - crosses
    );
}

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    let num = |i: usize| {
        args[i]
            .parse::<usize>()
            .expect("expected a nonnegative integer")
    };
    match args.first().map(String::as_str) {
        Some("cross") if args.len() == 5 => {
            let corner = num(4);
            assert!(corner <= 1);
            println!("{}", cross_distance(num(1), num(2), num(3), corner == 1));
        }
        Some("parallel") if args.len() == 5 => {
            println!("{}", parallel_distance(num(1), num(2), num(3), num(4)));
        }
        Some("opening") if args.len() == 3 => {
            let (n, k) = (num(1), num(2));
            assert!((1..=n).contains(&k));
            println!("{}", cross_distance(n, k - 1, 0, true));
        }
        Some("check") if args.len() == 1 => {
            for n in [3, 5, 7] {
                check_shapes(n);
            }
        }
        _ => panic!(
            "use check, opening N K, parallel N HOLES_A HOLES_B OVERLAP, or cross N ROW_ARM_HOLES COLUMN_ARM_HOLES CORNER_HOLE_0_OR_1"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nim21_square::{lines, pairing::has_pairing};

    #[test]
    fn three_by_three_all_cross_masks_and_all_paired_targets() {
        let masks = lines(3, 3);
        let paired: Vec<_> = (0u64..512).filter(|&b| has_pairing(b, &masks)).collect();
        for row in 0u64..4 {
            for col in 0u64..4 {
                for corner in [false, true] {
                    let holes = row << 1 | (col & 1) << 3 | (col & 2) << 5 | u64::from(corner);
                    let source = 511 ^ holes;
                    let expected = cross_distance(
                        3,
                        row.count_ones() as usize,
                        col.count_ones() as usize,
                        corner,
                    );
                    assert_eq!(
                        paired
                            .iter()
                            .map(|&b| (source ^ b).count_ones() as usize)
                            .min(),
                        Some(expected)
                    );
                    assert_eq!(
                        paired
                            .iter()
                            .filter(|&&b| b & !source == 0)
                            .map(|&b| (source ^ b).count_ones() as usize)
                            .min(),
                        Some(expected)
                    );
                }
            }
        }
    }
}
