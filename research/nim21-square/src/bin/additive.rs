//! Can Second win while handing over only boards of even marked-cell parity?
use nim21_square::{labelled_nimbers, lines, moves};

fn safe_table(n: usize, marked: u64) -> Vec<u8> {
    let masks = lines(n, n);
    let mut flags = vec![0u8; 1 << (n * n)];
    for board in 0..flags.len() {
        let b = board as u64;
        let mut safe = (b & marked).count_ones().is_multiple_of(2);
        let mut reaches_safe = false;
        for removed in moves(b, &masks) {
            let child = flags[(b ^ removed) as usize];
            safe &= child & 2 != 0;
            reaches_safe |= child & 1 != 0;
            if !safe && reaches_safe {
                break;
            }
        }
        flags[board] = u8::from(safe) | (u8::from(reaches_safe) << 1);
    }
    flags
}

fn safe_square(n: usize, marked: u64) -> bool {
    safe_table(n, marked).last().unwrap() & 1 != 0
}

fn cut(n: usize, marked_rows: usize, marked_cols: usize) -> u64 {
    (0..n * n).fold(0, |s, i| {
        s | (u64::from((i / n < marked_rows) ^ (i % n < marked_cols)) << i)
    })
}

// Independent two-turn recursion using explicitly masked row/column intersections.
fn three_recursive(marked: u64) -> bool {
    let masks = lines(3, 3);
    let legal: Vec<_> = (1u64..512)
        .filter(|m| masks.iter().any(|l| m & l == *m))
        .collect();
    fn secure(b: u64, marked: u64, legal: &[u64], memo: &mut [Option<bool>]) -> bool {
        if let Some(v) = memo[b as usize] {
            return v;
        }
        let value = (b & marked).count_ones().is_multiple_of(2)
            && legal.iter().filter(|&&a| a & b == a).all(|&a| {
                let c = b ^ a;
                legal
                    .iter()
                    .filter(|&&r| r & c == r)
                    .any(|&r| secure(c ^ r, marked, legal, memo))
            });
        memo[b as usize] = Some(value);
        value
    }
    secure(511, marked, &legal, &mut [None; 512])
}

fn check_three() {
    let mut viable = 0;
    for marked in 0u64..512 {
        let ok = safe_square(3, marked);
        assert_eq!(ok, three_recursive(marked));
        assert_eq!(ok, marked == 0 || marked.count_ones() == 8);
        viable += usize::from(ok);
    }
    println!(
        "3x3: both recurrences agree on all 512 markings. {viable} can be maintained: the empty marking or any eight cells."
    );
}

fn check_forced_four() {
    let n = 5;
    let values = labelled_nimbers(n, n);
    let full = values.len() as u64 - 1;
    let masks = lines(n, n);
    let board = full ^ 15;
    // The surviving cell in row zero is in column four.
    let mut winning: Vec<_> = moves(board, &masks)
        .filter(|&r| values[(board ^ r) as usize] == 0)
        .collect();
    winning.sort_unstable();
    winning.dedup();
    assert_eq!(winning, [masks[n + 4]]);
    println!(
        "5x5: direct mex on all {} labelled boards. Clearing the survivor's column is the sole winning reply to a four-cell opening.",
        values.len()
    );
}

// At horizon zero the handover must have the prescribed parity and still
// be an ordinary P position. Repeatedly let the opener choose an attack.
fn lasts_two(n: usize, marked: u64, values: &[u8]) -> bool {
    let masks = lines(n, n);
    let mut safe: Vec<_> = (0..values.len())
        .map(|b| values[b] == 0 && (b as u64 & marked).count_ones().is_multiple_of(2))
        .collect();
    for _ in 0..2 {
        let reach: Vec<_> = (0..safe.len())
            .map(|b| values[b] != 0 && moves(b as u64, &masks).any(|m| safe[b ^ m as usize]))
            .collect();
        for (b, s) in safe.iter_mut().enumerate() {
            *s &= moves(b as u64, &masks).all(|m| reach[b ^ m as usize]);
        }
    }
    *safe.last().unwrap()
}
fn check_cuts() {
    let values = labelled_nimbers(4, 4);
    for a in 0..=4 {
        for b in 0..=4 {
            assert_eq!(
                lasts_two(4, cut(4, a, b), &values),
                a % 2 == 0 && b % 2 == 0
            );
            assert_eq!(safe_square(4, cut(4, a, b)), a % 2 == 0 && b % 2 == 0);
        }
    }
    println!(
        "4x4: all 25 row/column count pairs checked. A cut marking can be maintained exactly when both counts are even. All other cuts can be broken within two winning replies."
    );
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        None | Some("check") => {
            check_three();
            check_cuts();
            check_forced_four();
        }
        Some("direct-five") => {
            for (a, b) in [(0, 2), (0, 4), (2, 2), (2, 4), (4, 4)] {
                assert!(!safe_square(5, cut(5, a, b)));
                println!(
                    "5x5 direct parity recurrence: {a} marked rows, {b} marked columns, no winning strategy preserves the cut."
                );
            }
        }
        _ => panic!("use check or direct-five"),
    }
}
