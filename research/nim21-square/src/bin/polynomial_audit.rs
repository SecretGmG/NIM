//! Independent labelled verification of the mandatory boards and five scores.
//! Reads explicit masks, never calls the isomorphism-DAG solver.
use nim21_square::{labelled_nimbers, lines, moves};
use std::{
    collections::{HashMap, HashSet},
    fs,
};

const N: usize = 5;
const COUNT: usize = 1 << 25;
fn next_permutation(p: &mut [usize; N]) -> bool {
    let Some(i) = (0..N - 1).rev().find(|&i| p[i] < p[i + 1]) else {
        return false;
    };
    let j = (i + 1..N).rev().find(|&j| p[i] < p[j]).unwrap();
    p.swap(i, j);
    p[i + 1..].reverse();
    true
}
fn orbit(b: u32) -> HashSet<u32> {
    let cells: Vec<_> = (0..25)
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
fn check_markings(values: &[u8], forbidden: &[u64], bits: usize) -> u64 {
    let mask = u64::MAX >> (64 - bits);
    let mut win = vec![0u64; COUNT];
    let masks = lines(N, N);
    for b in 0..COUNT {
        if values[b] == 0 {
            let mut good = mask & !forbidden[b];
            for take in moves(b as u64, &masks) {
                good &= win[b ^ take as usize];
                if good == 0 {
                    break;
                }
            }
            win[b] = good;
        } else {
            let mut good = 0;
            for take in moves(b as u64, &masks) {
                let child = b ^ take as usize;
                if values[child] == 0 {
                    good |= win[child];
                    if good == mask {
                        break;
                    }
                }
            }
            win[b] = good;
        }
    }
    win[COUNT - 1]
}
fn rank_at_five(boards: &[u32]) -> usize {
    let mut seen = HashSet::new();
    let mut rows = vec![0u64; boards.len()];
    let mut cols = 0;
    for m in 1..COUNT as u32 {
        if m.count_ones() > 5 || seen.contains(&m) {
            continue;
        }
        let copies = orbit(m);
        for (&board, signature) in boards.iter().zip(&mut rows) {
            if copies.iter().filter(|&&v| board & v == v).count() % 2 == 1 {
                *signature |= 1 << cols;
            }
        }
        seen.extend(copies);
        cols += 1;
    }
    let mut rank = 0;
    for col in 0..cols {
        if let Some(pivot) = (rank..rows.len()).find(|&i| rows[i] >> col & 1 != 0) {
            rows.swap(rank, pivot);
            let r = rows[rank];
            for other in &mut rows[rank + 1..] {
                if *other >> col & 1 != 0 {
                    *other ^= r;
                }
            }
            rank += 1;
        }
    }
    assert_eq!(cols, 37);
    rank
}
type Patterns = HashMap<(usize, usize), HashMap<u32, u8>>;
fn compact_patterns(polys: &[Vec<u32>]) -> Patterns {
    let mut by_size = Patterns::new();
    let masks = lines(5, 5);
    for (j, terms) in polys.iter().enumerate() {
        for &m in terms {
            assert!(!nim21_square::pairing::has_pairing(u64::from(m), &masks));
            for copy in orbit(m) {
                let rows = (0..5)
                    .filter(|&r| (copy >> (5 * r)) & 31 != 0)
                    .collect::<Vec<_>>();
                let cols = (0..5)
                    .filter(|&c| (copy >> c) & 0x108421 != 0)
                    .collect::<Vec<_>>();
                if rows.iter().copied().ne(0..rows.len()) || cols.iter().copied().ne(0..cols.len())
                {
                    continue;
                }
                let mask = (0..rows.len())
                    .fold(0, |b, r| b | (((copy >> (5 * r)) & 31) << (r * cols.len())));
                *by_size
                    .entry((rows.len(), cols.len()))
                    .or_default()
                    .entry(mask)
                    .or_default() |= 1 << j;
            }
        }
    }
    by_size
}
fn score(n: usize, holes: u64, patterns: &Patterns) -> u8 {
    let mut value = 0;
    for (&(h, w), terms) in patterns {
        if h > n || w > n {
            continue;
        }
        // For each support rectangle, count its missing-cell configuration modulo two.
        let mut odd = HashSet::new();
        for rs in (0..1u32 << n).filter(|s| s.count_ones() as usize == h) {
            for cs in (0..1u32 << n).filter(|s| s.count_ones() as usize == w) {
                let mut compact = 0;
                for (i, r) in (0..n).filter(|r| rs >> r & 1 != 0).enumerate() {
                    for (j, c) in (0..n).filter(|c| cs >> c & 1 != 0).enumerate() {
                        compact |= (((holes >> (n * r + c)) & 1) as u32) << (w * i + j);
                    }
                }
                if !odd.insert(compact) {
                    odd.remove(&compact);
                }
            }
        }
        for missing in odd {
            for (shape, term) in terms {
                if shape & missing == 0 {
                    value ^= term;
                }
            }
        }
    }
    value
}
fn lifts(polys: &[Vec<u32>]) {
    let patterns = compact_patterns(polys);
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
    println!("All five scores lift to winning 3x3 strategies.");
    let profile = fs::read_to_string("results/historical-7.txt").unwrap();
    let mut survivors = 31 ^ score(7, 0, &patterns);
    let mut openings = 0;
    for line in profile.lines().filter(|s| s.starts_with("k=")) {
        openings += 1;
        let k: usize = line.split_whitespace().next().unwrap()[2..]
            .parse()
            .unwrap();
        let base = (1u64 << k) - 1;
        let mut possible = 0;
        for term in line.split_once("replies=").unwrap().1.split_whitespace() {
            let (name, args) = term.strip_suffix(')').unwrap().split_once('(').unwrap();
            let (left, right) = args.split_once(',').unwrap();
            let (a, b): (usize, usize) = (left.parse().unwrap(), right.parse().unwrap());
            let take = match name {
                "other-row" => (((1 << a) - 1) | (((1 << b) - 1) << k)) << 7,
                "intact-col" | "hit-col" => {
                    let c = if name == "hit-col" { 0 } else { k };
                    (1..=b).fold((a as u64) << c, |v, r| v | 1 << (7 * r + c))
                }
                _ => panic!("unknown reply type"),
            };
            assert_eq!(take & base, 0);
            possible |= 31 ^ score(7, base | take, &patterns);
        }
        survivors &= possible;
    }
    assert_eq!(openings, 7);
    assert_eq!(survivors, 28);
    println!(
        "On the historical 7x7 opening profiles the direct lifts numbered 3, 4 and 5 admit a zero-score winning reply at every opening. Lifts 1 and 2 fail."
    );
}
fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "results/polynomial.txt".into());
    let s = fs::read_to_string(path).unwrap();
    let mut boards = Vec::new();
    let mut polys = Vec::new();
    for ln in s.lines() {
        let words: Vec<_> = ln.split_whitespace().collect();
        if words.len() == 2 && words[0].len() == 7 {
            let b = u32::from_str_radix(words[0], 16).unwrap();
            assert_eq!(Some(b.count_ones()), words[1].parse().ok());
            boards.push(b);
        }
        if ln.starts_with("Coefficients ") {
            let (_, terms) = ln.split_once("in hex: ").unwrap();
            polys.push(
                terms
                    .split_whitespace()
                    .map(|w| u32::from_str_radix(w, 16).unwrap())
                    .collect::<Vec<_>>(),
            );
        }
    }
    assert_eq!(boards.len(), 95);
    assert_eq!(polys.len(), 5);
    let values = labelled_nimbers(N, N);
    for batch in boards.chunks(64) {
        let mut no = vec![0u64; COUNT];
        for (i, &b) in batch.iter().enumerate() {
            for t in orbit(b) {
                no[t as usize] |= 1 << i;
            }
        }
        assert_eq!(check_markings(&values, &no, batch.len()), 0);
    }
    println!(
        "Each of the 95 specified handovers is unavoidable, checked on all {COUNT} labelled boards."
    );
    assert_eq!(rank_at_five(&boards), 37);
    println!("Their labelled pattern counts have full rank 37 through degree five.");
    // Expand each polynomial on the Boolean cube by the subset zeta transform.
    let mut coeff = vec![0u8; COUNT];
    for (i, poly) in polys.iter().enumerate() {
        for &m in poly {
            for t in orbit(m) {
                coeff[t as usize] ^= 1 << i;
            }
        }
    }
    for j in 0..25 {
        for chunk in coeff.chunks_exact_mut(2 << j) {
            let (low, high) = chunk.split_at_mut(1 << j);
            for (&a, b) in low.iter().zip(high) {
                *b ^= a;
            }
        }
    }
    let no: Vec<_> = coeff.into_iter().map(u64::from).collect();
    assert_eq!(check_markings(&values, &no, 5), 31);
    println!(
        "Each of the five listed degree-six scores can be maintained by a winning strategy on the labelled 5x5."
    );
    lifts(&polys);
}
