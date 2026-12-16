//! Can a winning strategy on the inner square be replayed while two new
//! rows and columns stay full? Check some necessary endgames, not the full
//! 9×9 game. Pass inner row masks as decimal integers, e.g. 3 3 2 1.
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use std::sync::Mutex;

type Board = [u16; 9];

// Placing nine input bits nine positions apart makes them a column.
const fn columns() -> [u128; 512] {
    let mut a = [0; 512];
    let mut i = 0;
    while i < 512 {
        let mut j = 0;
        while j < 9 {
            a[i] |= (((i >> j) & 1) as u128) << (9 * j);
            j += 1;
        }
        i += 1;
    }
    a
}

fn transpose(b: Board) -> Board {
    static COL: [u128; 512] = columns();
    let mut v = 0u128;
    for (i, row) in b.into_iter().enumerate() {
        v |= COL[row as usize] << i;
    }
    std::array::from_fn(|i| ((v >> (9 * i)) & 511) as u16)
}

// Every step is a genuine relabelling. Different keys for isomorphic
// positions only cost cache hits.
fn key(b: Board) -> Board {
    fn sort(mut b: Board) -> Board {
        for x in &mut b {
            *x |= (x.count_ones() as u16) << 9;
        }
        b.sort_unstable();
        for x in &mut b {
            *x &= 511;
        }
        b
    }
    let mut a = sort(b);
    let mut c = sort(transpose(a));
    for _ in 0..9 {
        let d = sort(transpose(c));
        if d == a {
            break;
        }
        a = d;
        c = sort(transpose(a));
    }
    a.min(c)
}

fn any_move(b: Board, mut f: impl FnMut(Board) -> bool) -> bool {
    for mut v in [b, transpose(b)] {
        let u = transpose(v);
        // If several columns agree, take the first k of them for each k.
        let mut prev = [0u16; 9];
        for j in 1..9 {
            if let Some(k) = u[..j].iter().rposition(|&c| c == u[j]) {
                prev[j] = 1 << k;
            }
        }
        for i in (0..9).rev() {
            let row = v[i];
            if row == 0 || v[i + 1..].contains(&row) {
                continue;
            }
            let mut x = row;
            while x > 0 {
                let mut todo = x;
                while todo != 0 {
                    if prev[todo.trailing_zeros() as usize] & !x != 0 {
                        break;
                    }
                    todo &= todo - 1;
                }
                if todo == 0 {
                    v[i] = row ^ x;
                    if f(v) {
                        return true;
                    }
                    v[i] = row;
                }
                x = (x - 1) & row;
            }
        }
    }
    false
}

// For the target comparison we need a true isomorphism test. Enumerate
// orders of the nonempty rows, sorting the columns in each order. There
// are at most six nonempty rows in either orientation of the target.
fn shape(b: Board) -> Board {
    fn visit(rows: &mut Board, i: usize, best: &mut Board) {
        if i == rows.len() {
            let mut cols = transpose(*rows);
            cols.sort_unstable();
            *best = (*best).min(cols);
            return;
        }
        for j in i..rows.len() {
            rows.swap(i, j);
            visit(rows, i + 1, best);
            rows.swap(i, j);
        }
    }
    let mut best = [u16::MAX; 9];
    for mut rows in [b, transpose(b)] {
        rows.sort_unstable();
        let start = rows.partition_point(|&x| x == 0);
        visit(&mut rows, start, &mut best);
    }
    best
}

fn cells(b: Board) -> u32 {
    b.iter().map(|x| x.count_ones()).sum()
}

// A P position requires answering every attack. An N position offers
// the responder a choice among its P children. Return (is losing, target
// can be forced against every winning strategy of the responder).
fn outcomes(b: Board, target: Board, memo: &mut FxHashMap<Board, (bool, bool)>) -> (bool, bool) {
    let b = key(b);
    if let Some(&r) = memo.get(&b) {
        return r;
    }
    let mut losing = true;
    let mut forced_if_losing = cells(b) == cells(target) && shape(b) == target;
    let mut forced_if_winning = true;
    any_move(b, |x| {
        let (p, forced) = outcomes(x, target, memo);
        if p {
            losing = false;
            forced_if_winning &= forced;
        } else {
            forced_if_losing |= forced;
        }
        !losing && !forced_if_winning
    });
    let result = (
        losing,
        if losing {
            forced_if_losing
        } else {
            forced_if_winning
        },
    );
    memo.insert(b, result);
    result
}

// Only parallelize at the root. Compare the entire board inside each shard.
struct Search(Vec<Mutex<FxHashMap<Board, bool>>>);

impl Search {
    fn new() -> Self {
        Self((0..4096).map(|_| Mutex::default()).collect())
    }

    fn winning(&self, b: Board) -> bool {
        let b = key(b);
        let hash = b.iter().fold(0u64, |k, &x| {
            k.wrapping_mul(0x9e3779b97f4a7c15)
                .wrapping_add(u64::from(x))
        });
        let shard = &self.0[(hash >> 52) as usize];
        if let Some(&win) = shard.lock().unwrap().get(&b) {
            return win;
        }
        let win = any_move(b, |x| !self.winning(x));
        shard.lock().unwrap().insert(b, win);
        win
    }

    fn losing(&self, b: Board) -> bool {
        let mut children = Vec::new();
        any_move(b, |x| {
            children.push(key(x));
            false
        });
        children.sort_unstable();
        children.dedup();
        children.into_par_iter().all(|x| self.winning(x))
    }
}

fn frame(n: usize, inner: Board) -> Board {
    std::array::from_fn(|i| {
        if i >= n {
            0
        } else if i < 2 {
            (1 << n) - 1
        } else {
            3 | (inner[i - 2] << 2)
        }
    })
}

fn main() {
    let rows: Vec<u16> = std::env::args()
        .skip(1)
        .map(|s| s.parse().unwrap())
        .collect();
    assert!(rows.len() <= 6 && rows.iter().all(|&x| x < 64));
    assert!(rows.iter().map(|x| x.count_ones()).sum::<u32>() <= 6);
    let mut target = [0; 9];
    target[..rows.len()].copy_from_slice(&rows);
    println!("inner rows {rows:?}");
    let target_shape = shape(target);
    let mut memo = FxHashMap::default();
    for n in [3, 5, 6] {
        if rows.len() <= n && rows.iter().all(|&x| x < 1 << n) {
            let full = std::array::from_fn(|r| if r < n { (1 << n) - 1 } else { 0 });
            let (losing, forced) = outcomes(full, target_shape, &mut memo);
            assert!(losing);
            println!("forced from {n}×{n}: {forced}");
        }
    }
    let eval = Search::new();
    for n in [5, 7, 9] {
        if rows.len() <= n - 2 && rows.iter().all(|&x| x < 1 << (n - 2)) {
            println!(
                "framed on {n}×{n}, losing: {}",
                eval.losing(frame(n, target))
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn six_cell_target_is_forced_but_breaks_on_extension() {
        let target = [3, 3, 2, 1, 0, 0, 0, 0, 0];
        let five = [31, 31, 31, 31, 31, 0, 0, 0, 0];
        let six = [63, 63, 63, 63, 63, 63, 0, 0, 0];
        let mut memo = FxHashMap::default();
        for square in [five, six] {
            assert_eq!(outcomes(square, shape(target), &mut memo), (true, true));
        }
        let mut seven = frame(7, target);
        let search = Search::new();
        assert!(search.winning(seven));
        // Remove the two new cells from the last one-cell inner row.
        seven[5] ^= 3;
        assert!(!search.winning(seven));
    }

    // The five-cell target fits in both the 5×5 and the 7×7 interior.
    // Removing a single cell in a new column wins on both extensions.
    fn check_frame(n: usize) {
        let search = Search::new();
        assert!(search.losing(frame(n, [0; 9])));
        let mut b = frame(n, [3, 1, 2, 4, 0, 0, 0, 0, 0]);
        assert_eq!(b[2], 15);
        b[2] ^= 1;
        assert!(search.losing(b));
    }

    #[test]
    fn five_cells_break_seven() {
        check_frame(7);
    }

    #[test]
    #[ignore = "solves the 36-cell framed position on 9×9"]
    fn five_cells_break_nine() {
        check_frame(9);
    }

    #[test]
    fn agrees_with_labelled_mex() {
        let e = Search::new();
        for (b, g) in nim21_square::labelled_nimbers(4, 4).into_iter().enumerate() {
            let mut rows = [0; 9];
            for (i, r) in rows.iter_mut().take(4).enumerate() {
                *r = ((b >> (4 * i)) & 15) as u16;
            }
            assert_eq!(e.winning(rows), g != 0);
        }
    }
    #[test]
    fn transpose_all_cells() {
        for i in 0..9 {
            for j in 0..9 {
                let mut row = [0; 9];
                row[i] = 1 << j;
                let mut col = [0; 9];
                col[j] = 1 << i;
                assert_eq!(transpose(row), col);
            }
        }
    }
}
