//! Verify a line against every winning defence. After each reply the
//! attacker may relabel the board to the displayed representative.
use nim21_square::{lines, moves};
use taking_game::{Builder, Evaluator, Nodes};

struct Round {
    attack: u64,
    reply: u64,
}

fn row(n: usize, r: usize, mask: u64) -> u64 {
    mask << (r * n)
}

fn col(n: usize, c: usize, mask: u64) -> u64 {
    (0..n).map(|r| ((mask >> r) & 1) << (r * n + c)).sum()
}

fn five() -> [Round; 4] {
    [
        Round {
            attack: row(5, 4, 7),
            reply: row(5, 3, 31),
        },
        Round {
            attack: row(5, 2, 31),
            reply: col(5, 4, 17),
        },
        Round {
            attack: col(5, 3, 3),
            reply: row(5, 1, 16),
        },
        Round {
            attack: row(5, 1, 1),
            reply: row(5, 0, 2),
        },
    ]
}

fn seven() -> [Round; 5] {
    [
        Round {
            attack: row(7, 6, 32),
            reply: col(7, 6, 120),
        },
        Round {
            attack: col(7, 5, 63),
            reply: col(7, 4, 63),
        },
        Round {
            attack: col(7, 3, 127),
            reply: col(7, 2, 123),
        },
        Round {
            attack: col(7, 1, 7),
            reply: col(7, 0, 125),
        },
        Round {
            attack: row(7, 0, 64),
            reply: col(7, 1, 120),
        },
    ]
}

// Enumerate permutations of rows, then sort the columns. Test both
// orientations. Equal rows need only be tried once at each depth.
fn shape(n: usize, board: u64) -> [u8; 7] {
    fn visit(rows: &mut [u8], i: usize, best: &mut [u8; 7]) {
        if i == rows.len() {
            let mut cols = [0; 7];
            for (r, &x) in rows.iter().enumerate() {
                for (c, col) in cols.iter_mut().enumerate() {
                    *col |= ((x >> c) & 1) << r;
                }
            }
            cols.sort_unstable();
            *best = (*best).min(cols);
            return;
        }
        for j in i..rows.len() {
            if rows[i..j].contains(&rows[j]) {
                continue;
            }
            rows.swap(i, j);
            visit(rows, i + 1, best);
            rows.swap(i, j);
        }
    }
    let mut best = [u8::MAX; 7];
    for transpose in [false, true] {
        let mut rows = [0; 7];
        for (r, x) in rows[..n].iter_mut().enumerate() {
            for c in 0..n {
                let i = if transpose { c * n + r } else { r * n + c };
                *x |= (((board >> i) & 1) as u8) << c;
            }
        }
        visit(&mut rows[..n], 0, &mut best);
    }
    best
}

fn check(n: usize, rounds: &[Round]) {
    let eval = Evaluator::new();
    let square = Builder::rect(n, n).build();
    let masks = lines(n, n);
    let full = (1 << (n * n)) - 1;
    let losing = |b: u64| eval.has_nimber(&square.play(Nodes::from(full ^ b)).parts(), 0);
    let mut board = full;
    for (i, &Round { attack, reply }) in rounds.iter().enumerate() {
        assert!(moves(board, &masks).any(|m| m == attack));
        let after = board ^ attack;
        let mut replies: Vec<_> = moves(after, &masks).collect();
        replies.sort_unstable();
        replies.dedup();
        assert!(replies.contains(&reply));
        board = after ^ reply;
        let target = shape(n, board);
        let mut count = 0;
        for &m in &replies {
            if losing(after ^ m) {
                assert_eq!(
                    shape(n, after ^ m),
                    target,
                    "round {} unexpected {m:x}",
                    i + 1
                );
                count += 1;
            } else {
                assert_ne!(m, reply);
            }
        }
        assert!(count > 0);
        println!(
            "{n}×{n} round {}: {} - {} - {} = {}, {count}/{} winning replies, one shape",
            i + 1,
            (after | attack).count_ones(),
            attack.count_ones(),
            reply.count_ones(),
            board.count_ones(),
            replies.len()
        );
    }
    let target = row(n, 0, 3) | row(n, 1, 1) | row(n, 2, 2) | row(n, 3, 4);
    assert_eq!(shape(n, board), shape(n, target));
}

fn main() {
    check(5, &five());
    check(7, &seven());
}

#[cfg(test)]
mod tests {
    use super::*;

    // Any five cells use at most five rows and five columns. Check
    // the small-board classification directly, without canonical caching.
    #[test]
    fn smallest_unpaired_losing_shape() {
        fn losing(b: u64, masks: &[u64]) -> bool {
            moves(b, masks).all(|m| !losing(b ^ m, masks))
        }
        fn visit(b: u64, start: usize, masks: &[u64], target: [u8; 7]) {
            if b.count_ones() == 5 {
                assert_eq!(losing(b, masks), shape(5, b) == target);
                return;
            }
            if losing(b, masks) {
                assert!(nim21_square::pairing::has_pairing(b, masks));
            }
            for i in start..25 {
                visit(b | (1 << i), i + 1, masks, target);
            }
        }
        visit(0, 0, &lines(5, 5), shape(5, 0x20823));
    }

    #[test]
    fn all_five_defences() {
        check(5, &five());
    }

    #[test]
    #[ignore = "solves the 7×7 singleton opening from scratch"]
    fn all_seven_defences() {
        check(7, &seven());
    }
}
