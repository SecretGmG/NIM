//! Exact win/loss search, with partial relabelling for reuse across branches.
//! Store the entire rearranged board as the key. Further relabellings can miss
//! cache hits, but cannot identify positions with different move trees.
use std::collections::HashMap;

fn transpose(mut x: u64) -> u64 {
    for (shift, mask) in [
        (7, 0x00aa00aa00aa00aa),
        (14, 0x0000cccc0000cccc),
        (28, 0x00000000f0f0f0f0),
    ] {
        let swap = (x ^ (x >> shift)) & mask;
        x ^= swap ^ (swap << shift);
    }
    x
}

fn order_rows(b: u64) -> u64 {
    let mut rows = b.to_le_bytes();
    rows.sort_unstable_by_key(|&row| (row.count_ones(), row));
    u64::from_le_bytes(rows)
}

fn key(board: u64) -> u64 {
    let a = order_rows(transpose(order_rows(board)));
    let b = order_rows(transpose(a));
    a.min(b)
}

#[derive(Default)]
struct Search {
    memo: HashMap<u64, bool>,
}

impl Search {
    fn winning(&mut self, board: u64) -> bool {
        if board == 0 {
            return false;
        }
        let board = key(board);
        if let Some(&value) = self.memo.get(&board) {
            return value;
        }
        let result = self.has_losing_child(board);
        self.memo.insert(board, result);
        result
    }

    fn has_losing_child(&mut self, board: u64) -> bool {
        for view in [board, transpose(board)] {
            let rows = view.to_le_bytes();
            for (r, &line) in rows.iter().enumerate() {
                if line == 0 || rows[..r].contains(&line) {
                    continue;
                }
                let shift = r * 8;
                let mut removed = line;
                while removed != 0 {
                    if !self.winning(view ^ (u64::from(removed) << shift)) {
                        return true;
                    }
                    removed = (removed - 1) & line;
                }
            }
        }
        false
    }
}

fn main() {
    let n: usize = std::env::args()
        .nth(1)
        .expect("supply an order 1..7")
        .parse()
        .unwrap();
    assert!((1..=7).contains(&n));
    let row = (1u64 << n) - 1;
    let full = (0..n).fold(0, |board, r| board | row << (r * 8));
    let mut search = Search::default();
    // Exhibit each child's outcome, even if a winning opening is found.
    for k in (1..=n).rev() {
        let win = search.winning(full ^ ((1 << k) - 1));
        println!(
            "k={k} next={} cached={}",
            if win { "N" } else { "P" },
            search.memo.len()
        );
    }
    println!(
        "{n}x{n} {} cached={}",
        if search.winning(full) { "N" } else { "P" },
        search.memo.len()
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direct_mex_agrees_on_all_four_by_four_positions() {
        let mut search = Search::default();
        for (bits, g) in nim21_square::labelled_nimbers(4, 4).into_iter().enumerate() {
            let padded = (0..4).fold(0, |mask, r| {
                mask | (((bits as u64 >> (4 * r)) & 15) << (8 * r))
            });
            assert_eq!(search.winning(padded), g != 0, "position {bits:x}");
        }
    }
    #[test]
    fn transpose_units() {
        for r in 0..8 {
            for c in 0..8 {
                assert_eq!(transpose(1 << (8 * r + c)), 1 << (8 * c + r));
            }
        }
    }
}
