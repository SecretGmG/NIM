//! Exact search for positions with five rows. Sorting whole rows or columns
//! preserves the game. The cache stores the actual relabelled matrix.
use std::collections::HashMap;
type Board = [u16; 5];

fn pack_bits(x: u16, mask: u16) -> u16 {
    #[cfg(all(target_arch = "x86_64", target_feature = "bmi2"))]
    {
        unsafe { std::arch::x86_64::_pext_u32(x.into(), mask.into()) as u16 }
    }
    #[cfg(not(all(target_arch = "x86_64", target_feature = "bmi2")))]
    {
        let mut out = 0;
        let mut target = 1u16;
        let mut use_bits = mask;
        while use_bits != 0 {
            let low = use_bits & use_bits.wrapping_neg();
            if x & low != 0 {
                out |= target;
            }
            target = target.wrapping_shl(1);
            use_bits &= use_bits - 1;
        }
        out
    }
}
fn key(mut b: Board) -> Board {
    b.sort_unstable_by_key(|&r| (r.count_ones(), r));
    // Stable radix-sort the columns by their five-bit neighbourhoods.
    for i in 0..5 {
        let ones = b[i];
        let k = ones.count_ones();
        if k == 0 || k == 16 {
            continue;
        }
        for row in &mut b {
            *row = pack_bits(*row, ones) | (pack_bits(*row, !ones) << k);
        }
    }
    b
}

#[derive(Default)]
struct Solver {
    memo: HashMap<Board, bool>,
}
impl Solver {
    fn win(&mut self, b: Board) -> bool {
        if b == [0; 5] {
            return false;
        }
        let b = key(b);
        if let Some(&v) = self.memo.get(&b) {
            return v;
        }
        let v = self.has_reply(b);
        self.memo.insert(b, v);
        v
    }
    fn has_reply(&mut self, b: Board) -> bool {
        // Identical columns are consecutive after radix sorting. In a row
        // retain a prefix of each such class, one choice per possible count.
        let mut change = 0;
        for row in b {
            change |= row ^ (row << 1);
        }
        for (i, &r) in b.iter().enumerate() {
            if r == 0 || b[..i].contains(&r) {
                continue;
            }
            let skip = r & !change;
            let mut take = r;
            while take > 0 {
                let mut child = b;
                child[i] ^= take;
                if !self.win(child) {
                    return true;
                }
                // Submasks in which selected bits of a class form a low
                // prefix. Decrement the rightmost nonempty class by one.
                let low = take & take.wrapping_neg();
                let mut last = low;
                while last < 32768 && (last << 1) & take & skip != 0 {
                    last <<= 1;
                }
                take = (take ^ last) | ((low - 1) & r);
            }
        }
        let mut columns = change;
        while columns != 0 {
            let c = columns & columns.wrapping_neg();
            columns &= columns - 1;
            let t = b
                .iter()
                .enumerate()
                .fold(0usize, |t, (r, &row)| t | (usize::from(row & c != 0) << r));
            let mut sub = t;
            while sub != 0 {
                if sub.count_ones() > 1 {
                    let mut child = b;
                    for (r, row) in child.iter_mut().enumerate() {
                        if sub & (1 << r) != 0 {
                            *row ^= c;
                        }
                    }
                    if !self.win(child) {
                        return true;
                    }
                }
                sub = (sub - 1) & t;
            }
        }
        false
    }
}
fn main() {
    if std::env::args().nth(1).as_deref() == Some("all-nine") {
        use nim21_square::multisets::{Multisets, P};
        let table = Multisets::<32>::new(9, 9);
        for k in 0..=9 {
            let mut c = [0; 32];
            c[31] = 9 - k;
            c[15] = k;
            assert_eq!(table.state(&c) & P != 0, k == 7);
        }
        for k in 1..=5 {
            let mut c = [0; 32];
            c[31] = 8;
            c[31 >> k] += 1;
            assert_eq!(table.state(&c) & P != 0, k == 3);
        }
        println!(
            "All {} multisets on 5x9. Exactly two winning opening types: take seven in a row or three in a column.",
            table.len()
        );
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("check-eleven") {
        use nim21_square::multisets::{Multisets, P};
        let table = Multisets::<32>::new(11, 4);
        let mut c = [0; 32];
        c[15] = 7;
        c[31] = 4;
        assert_ne!(table.state(&c) & P, 0);
        println!(
            "{} multisets on 5x11 with at most four cells in the last row. Retaining four is P.",
            table.len()
        );
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("check-nine") {
        use nim21_square::multisets::{Multisets, P};
        let table = Multisets::<32>::new(9, 2);
        let mut c = [0; 32];
        c[15] = 7;
        c[31] = 2;
        assert_ne!(table.state(&c) & P, 0);
        println!(
            "{} five-row column multisets checked; four full rows of nine plus a row of two is P.",
            table.len()
        );
        return;
    }
    let width: usize = std::env::args()
        .nth(1)
        .expect("supply width 1 to 15")
        .parse()
        .unwrap();
    assert!((1..=15).contains(&width));
    let row = (1 << width) - 1;
    let mut sol = Solver::default();
    for s in 0..=width {
        let result = sol.win([(1 << s) - 1, row, row, row, row]);
        println!(
            "5x{width} last row {s} {} cached {}",
            if result { "N" } else { "P" },
            sol.memo.len()
        );
    }
    if std::env::args().nth(2).as_deref() == Some("rows-only") {
        return;
    }
    for take in 1..=5 {
        let mut board = [row; 5];
        for r in &mut board[..take] {
            *r ^= 1;
        }
        let result = sol.win(board);
        println!(
            "5x{width} remove {take} from one column {}",
            if result { "N" } else { "P" }
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn small() {
        let g = nim21_square::labelled_nimbers(5, 3);
        let mut s = Solver::default();
        for (i, v) in g.into_iter().enumerate() {
            let b = std::array::from_fn(|r| ((i >> (3 * r)) & 7) as u16);
            assert_eq!(s.win(b), v != 0, "board {i:x}");
        }
    }
}
