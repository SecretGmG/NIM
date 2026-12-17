//! The degree-six parity scores of PATTERNS.md. Each score is the parity of
//! the number of placements of some 5×5 cell patterns, counted on boards of
//! any side by the support rectangles of those patterns.
use std::collections::{HashMap, HashSet};

const N: usize = 5;

fn next_permutation(p: &mut [usize; N]) -> bool {
    let Some(i) = (0..N - 1).rev().find(|&i| p[i] < p[i + 1]) else {
        return false;
    };
    let j = (i + 1..N).rev().find(|&j| p[i] < p[j]).unwrap();
    p.swap(i, j);
    p[i + 1..].reverse();
    true
}

/// Every image of a 5×5 row-major mask under row and column permutations
/// and transposition.
pub fn orbit(b: u32) -> HashSet<u32> {
    let cells: Vec<_> = (0..N * N)
        .filter(|i| b >> i & 1 == 1)
        .map(|i| (i / N, i % N))
        .collect();
    let mut set = HashSet::new();
    let mut rows = [0, 1, 2, 3, 4];
    loop {
        let mut cols = [0, 1, 2, 3, 4];
        loop {
            let (mut a, mut t) = (0u32, 0u32);
            for &(r, c) in &cells {
                a |= 1 << (N * rows[r] + cols[c]);
                t |= 1 << (N * cols[c] + rows[r]);
            }
            set.insert(a);
            set.insert(t);
            if !next_permutation(&mut cols) {
                break;
            }
        }
        if !next_permutation(&mut rows) {
            break;
        }
    }
    set
}

/// The monomial lists of `results/polynomial.txt`, one per score, in order.
pub fn parse_polynomials(text: &str) -> Vec<Vec<u32>> {
    text.lines()
        .filter(|line| line.starts_with("Coefficients "))
        .map(|line| {
            let (_, terms) = line
                .split_once("in hex: ")
                .expect("coefficient line without monomials");
            terms
                .split_whitespace()
                .map(|w| u32::from_str_radix(w, 16).expect("hexadecimal monomial"))
                .collect()
        })
        .collect()
}

/// Placements compacted to their support rectangle, grouped by its size.
/// For each compact mask, bit j says whether it is a term of score j.
pub type Patterns = HashMap<(usize, usize), Vec<(u32, u8)>>;

pub fn patterns(polys: &[Vec<u32>]) -> Patterns {
    assert!(polys.len() <= 8);
    let mut by_size: HashMap<(usize, usize), HashMap<u32, u8>> = HashMap::new();
    for (j, terms) in polys.iter().enumerate() {
        for &m in terms {
            for copy in orbit(m) {
                let rows: Vec<_> = (0..N).filter(|&r| (copy >> (N * r)) & 31 != 0).collect();
                let cols: Vec<_> = (0..N).filter(|&c| (copy >> c) & 0x108421 != 0).collect();
                // Keep the placement that occupies the first rows and columns.
                if rows.iter().copied().ne(0..rows.len()) || cols.iter().copied().ne(0..cols.len())
                {
                    continue;
                }
                let mask = (0..rows.len())
                    .fold(0, |b, r| b | (((copy >> (N * r)) & 31) << (r * cols.len())));
                *by_size
                    .entry((rows.len(), cols.len()))
                    .or_default()
                    .entry(mask)
                    .or_default() |= 1 << j;
            }
        }
    }
    by_size
        .into_iter()
        .map(|(k, v)| (k, v.into_iter().collect()))
        .collect()
}

/// Bit j is the parity of score j on the n×n board with the given holes,
/// row-major with stride n.
pub fn score(n: usize, holes: u64, patterns: &Patterns) -> u8 {
    assert!(n * n <= 64);
    let mut value = 0;
    let mut configs: Vec<u32> = Vec::new();
    for (&(h, w), terms) in patterns {
        if h > n || w > n {
            continue;
        }
        // The missing cells of every h×w support rectangle, counted mod two.
        configs.clear();
        for rs in (0..1u32 << n).filter(|s| s.count_ones() as usize == h) {
            for cs in (0..1u32 << n).filter(|s| s.count_ones() as usize == w) {
                let mut compact = 0;
                for (i, r) in (0..n).filter(|r| rs >> r & 1 != 0).enumerate() {
                    for (j, c) in (0..n).filter(|c| cs >> c & 1 != 0).enumerate() {
                        compact |= (((holes >> (n * r + c)) & 1) as u32) << (w * i + j);
                    }
                }
                configs.push(compact);
            }
        }
        configs.sort_unstable();
        for run in configs.chunk_by(|a, b| a == b) {
            if run.len() % 2 == 1 {
                for &(shape, term) in terms {
                    if shape & run[0] == 0 {
                        value ^= term;
                    }
                }
            }
        }
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lines, moves};

    fn recorded() -> Patterns {
        let polys = parse_polynomials(include_str!("../results/polynomial.txt"));
        assert_eq!(polys.len(), 5);
        patterns(&polys)
    }

    #[test]
    fn orbit_of_a_domino() {
        // Two cells in a row: 5 rows × 20 ordered column pairs / 2, twice.
        assert_eq!(orbit(0b11).len(), 100);
        assert_eq!(orbit(0).len(), 1);
    }

    #[test]
    fn scores_are_symmetric() {
        let patterns = recorded();
        let mut x = 0x2545_f491_4f6c_dd1du64;
        for n in [3, 4, 5, 6] {
            for _ in 0..20 {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                let holes = x & ((1u64 << (n * n)) - 1);
                let transposed =
                    (0..n * n).fold(0, |t, i| t | ((holes >> i) & 1) << (i % n * n + i / n));
                let rotated = (holes >> n) | ((holes & ((1 << n) - 1)) << (n * (n - 1)));
                let s = score(n, holes, &patterns);
                assert_eq!(s, score(n, transposed, &patterns));
                assert_eq!(s, score(n, rotated, &patterns));
            }
            assert_eq!(score(n, (1u64 << (n * n)) - 1, &patterns), 0);
        }
    }

    #[test]
    fn all_five_scores_lift_to_three_by_three() {
        // Same check as polynomial_audit: a winning 3×3 strategy keeps every
        // score at zero on every board it hands over.
        let patterns = recorded();
        let masks = lines(3, 3);
        let mut flags = [(0u8, 0u8); 512];
        for b in 0..512 {
            let mut secure = 31 ^ score(3, (511 ^ b) as u64, &patterns);
            let mut reaches = 0;
            for m in moves(b as u64, &masks) {
                let (s, r) = flags[b ^ m as usize];
                secure &= r;
                reaches |= s;
            }
            flags[b] = (secure, reaches);
        }
        assert_eq!(flags[511].0, 31);
    }
}
