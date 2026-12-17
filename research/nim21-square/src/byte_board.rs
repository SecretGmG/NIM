//! Boards of at most eight rows and eight columns in a `u64`, row `r` in
//! byte `r`. Every function here is a relabelling of rows, columns or the
//! two axes, so it never changes the game a board represents.

/// Reflect in the main diagonal.
pub fn transpose(mut x: u64) -> u64 {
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

/// Sort the rows by cell count, then by mask.
pub fn order_rows(b: u64) -> u64 {
    let mut rows = b.to_le_bytes();
    rows.sort_unstable_by_key(|&row| (row.count_ones(), row));
    u64::from_le_bytes(rows)
}

/// Sort rows and columns to a fixed point, from both orientations. Equal
/// keys mean equivalent boards. Equivalent boards may get different keys.
pub fn sort_fix(board: u64) -> u64 {
    let fix = |mut b: u64| {
        for _ in 0..16 {
            let next = transpose(order_rows(transpose(order_rows(b))));
            if next == b {
                break;
            }
            b = next;
        }
        b
    };
    fix(board).min(fix(transpose(board)))
}

/// Re-pack a row-major board of width `n` with one byte per row.
pub fn widen(b: u64, n: usize) -> u64 {
    assert!((1..=8).contains(&n));
    let row = (1u64 << n) - 1;
    (0..n).fold(0, |w, r| w | ((b >> (n * r)) & row) << (8 * r))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transpose_units() {
        for r in 0..8 {
            for c in 0..8 {
                assert_eq!(transpose(1 << (8 * r + c)), 1 << (8 * c + r));
            }
        }
    }

    // Row and column cell counts, as a multiset pair independent of axis.
    fn degrees(b: u64) -> [[u32; 8]; 2] {
        let count = |b: u64| {
            let mut d = b.to_le_bytes().map(u8::count_ones);
            d.sort_unstable();
            d
        };
        let mut both = [count(b), count(transpose(b))];
        both.sort_unstable();
        both
    }

    #[test]
    fn keys_are_relabellings() {
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        for _ in 0..1000 {
            x = x.rotate_left(17).wrapping_mul(0xbf58_476d_1ce4_e5b9) ^ 0x94d0;
            for b in [x, x & 0x0000_7f7f_7f7f_7f7f] {
                assert_eq!(transpose(transpose(b)), b);
                for k in [order_rows(b), sort_fix(b)] {
                    assert_eq!(degrees(k), degrees(b));
                }
                // Not a canonical form, but symmetric in the two axes.
                assert_eq!(sort_fix(b), sort_fix(transpose(b)));
                assert_eq!(order_rows(b), order_rows(b.swap_bytes()));
            }
        }
    }

    #[test]
    fn widen_keeps_cells() {
        assert_eq!(widen(0b111_010_001, 3), 0x07_02_01);
        assert_eq!(widen(u64::MAX >> 15, 7), 0x007f_7f7f_7f7f_7f7f);
    }
}
