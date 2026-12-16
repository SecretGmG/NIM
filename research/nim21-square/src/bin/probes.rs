//! Check opening sizes by ruling out moves that destroy a two-move
//! decomposition of the holes. No query for the outcome of the full board,
//! the opening or the test position is needed.
#[path = "probes/nine.rs"]
mod nine;

use nim21_square::{lines, moves};
use taking_game::{Builder, Evaluator, Nodes};

// Choose the line of the second move. All holes outside it must fit
// in the first move, which can then be padded to k along its own line.
fn split(h: u128, k: u32, lines: &[u128]) -> bool {
    k > 0
        && h.count_ones() > k
        && lines.iter().any(|&second| {
            let required = h & !second;
            required.count_ones() <= k
                && lines
                    .iter()
                    .any(|&first| required & !first == 0 && (h & first).count_ones() >= k)
        })
}

fn hook(n: usize, b: usize) -> u64 {
    (0..=b).fold(2, |h, r| h | (1 << (r * n)))
}

fn check(n: usize) {
    assert!(matches!(n, 3 | 5 | 7));
    let sq = Builder::rect(n, n).build();
    let eval = Evaluator::new();
    let l = lines(n, n);
    let axes: Vec<_> = l.iter().copied().map(u128::from).collect();
    let full = (1u64 << (n * n)) - 1;
    let mut covered = vec![false; n - 1];
    let tests = match n {
        3 => vec![("T(1,1)", hook(n, 1), 1..=1)],
        5 => vec![
            ("T(1,1)", hook(n, 1), 1..=2),
            ("parallel", 7 | (15 << n), 3..=3),
        ],
        7 => vec![("T(1,2)", hook(n, 2), 1..=3), ("T(1,4)", hook(n, 4), 4..=5)],
        _ => unreachable!(),
    };
    for (name, h, ks) in tests {
        let mut choices: Vec<_> = moves(full ^ h, &l).collect();
        choices.sort_unstable();
        choices.dedup();
        let mut wins = Vec::new();
        let mut outside = 0;
        for &c in &choices {
            let safe = ks.clone().all(|k| split(u128::from(h | c), k, &axes));
            outside += usize::from(!safe);
            if eval.has_nimber(&sq.play(Nodes::from(h | c)).parts(), 0) {
                assert!(safe, "winning escape on {n} {name}: {c:x}");
                wins.push(c);
            }
        }
        for k in ks.clone() {
            assert!(split(u128::from(h), k, &axes));
            covered[k as usize] = true;
        }
        println!(
            "{n}×{n} {name} k={ks:?}: {} moves, {outside} possible escapes, {} winning moves, 0 winning escapes",
            choices.len(),
            wins.len()
        );
        println!("  winning masks: {wins:x?}");
    }
    assert!(covered[1..].iter().all(|&x| x));
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--nine") {
        nine::report();
        return;
    }
    for n in [3, 5, 7] {
        check(n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn agrees_with_direct_splits() {
        let l = lines(4, 4);
        let axes: Vec<_> = l.iter().copied().map(u128::from).collect();
        for h in 0u64..1 << 16 {
            let mut sizes = [false; 5];
            for first in moves(h, &l) {
                let rest = h ^ first;
                if rest != 0 && l.iter().any(|&line| rest & !line == 0) {
                    sizes[first.count_ones() as usize] = true;
                }
            }
            for (k, &expected) in sizes.iter().enumerate() {
                assert_eq!(
                    split(u128::from(h), k as u32, &axes),
                    expected,
                    "h={h:x} k={k}"
                );
            }
        }
    }
    #[test]
    fn first_hook_fails_on_five() {
        let l = lines(5, 5);
        let axes: Vec<_> = l.iter().copied().map(u128::from).collect();
        let h = hook(5, 2);
        let sq = Builder::rect(5, 5).build();
        let eval = Evaluator::new();
        let escape = moves(((1 << 25) - 1) ^ h, &l)
            .find(|&c| {
                !split(u128::from(h | c), 3, &axes)
                    && eval.has_nimber(&sq.play(Nodes::from(h | c)).parts(), 0)
            })
            .unwrap();
        assert_eq!(escape, 0xd0000);
    }

    #[test]
    fn small_squares() {
        check(3);
        check(5);
    }
}
