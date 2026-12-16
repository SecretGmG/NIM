//! Necessary conditions for a winning 9×9 opening. No game outcomes
//! are queried. Each profile can answer only a bounded weight of attacks.
use super::split;
use std::collections::{BTreeMap, BTreeSet};

type Profile = [[u64; 9]; 2];

fn axes() -> [u128; 18] {
    let mut masks = [0; 18];
    for r in 0..9 {
        for c in 0..9 {
            masks[r] |= 1 << (9 * r + c);
            masks[9 + c] |= 1 << (9 * r + c);
        }
    }
    masks
}

// For each row record how many holes it has in columns of each
// degree, with one base-16 digit per degree (at most nine holes).
// Do the same for the other axis. Sorting removes the labels. A collision
// between inequivalent boards can only weaken the lower bound.
fn profile(holes: u128, lines: &[u128; 18]) -> Profile {
    let degree = lines.map(|l| (holes & l).count_ones());
    let mut p = [[0u64; 9]; 2];
    let mut bits = holes;
    while bits != 0 {
        let i = bits.trailing_zeros() as usize;
        bits &= bits - 1;
        let (r, c) = (i / 9, i % 9);
        p[0][r] += 1u64 << (4 * degree[9 + c]);
        p[1][c] += 1u64 << (4 * degree[r]);
    }
    for axis in &mut p {
        axis.sort_unstable();
    }
    p.sort_unstable();
    p
}

fn options(holes: u128, k: u32, lines: &[u128; 18]) -> BTreeSet<Profile> {
    let mut set = BTreeSet::new();
    for &line in lines {
        let live = line & !holes;
        let mut c = live;
        while c != 0 {
            if !split(holes | c, k, lines) {
                set.insert(profile(holes | c, lines));
            }
            c = (c - 1) & live;
        }
    }
    set
}

// Parallel attacks are described by size and overlap with the opening.
// For a column choose a hit or unhit column and whether to take its top.
fn attacks(k: u32) -> Vec<u128> {
    let mut result = vec![];
    let low = |n| (1u128 << n) - 1;
    for j in 1u32..=9 {
        for t in j.saturating_sub(9 - k)..=j.min(k) {
            result.push((low(t) | (low(j - t) << k)) << 9);
        }
    }
    let mut below = 0;
    for i in 0..=8 {
        if i > 0 {
            below |= 1 << (9 * i);
            result.push(below);
            result.push(below << k);
        }
        result.push((below | 1) << k);
    }
    result
}

// One decimal digit per entry of attacks(k). Integer programming found
// these weights. Their provenance and optimality play no role in the check.
const WEIGHTS: [&str; 7] = [
    "100100100001100010000100000000000000000000",
    "212210001222122122121225000044000032032032032032",
    "4111234352100031340120122132001200032201131211121221",
    "112210000212231010011102011211000221001020101120111111",
    "212221222302112012311102121121000111121110011110021112",
    "1122221212022310212131102121000010101021000021001121",
    "112122122122122120021031000121111121111020001121",
];

fn bound(k: u32) -> (u32, u32, u32) {
    let lines = axes();
    let a = (1u128 << k) - 1;
    let tests = attacks(k);
    let digits = WEIGHTS[k as usize - 1];
    assert_eq!(tests.len(), digits.len());
    let mut total = 0;
    let mut load = BTreeMap::<Profile, u32>::new();
    for (b, digit) in tests.into_iter().zip(digits.chars()) {
        let weight = digit.to_digit(10).unwrap();
        if weight == 0 {
            continue;
        }
        assert!(b != 0 && a & b == 0 && lines.iter().any(|&l| b & !l == 0));
        assert!(split(a | b, k, &lines));
        let profiles = options(a | b, k, &lines);
        assert!(!profiles.is_empty());
        // Multiple continuations with the same profile answer only
        // one test here, so count its weight once.
        for p in profiles {
            *load.entry(p).or_default() += weight;
        }
        total += weight;
    }
    let max = load.into_values().max().unwrap();
    (total, max, total.div_ceil(max))
}

pub(super) fn report() {
    for k in 1..=7 {
        let (total, max, count) = bound(k);
        println!(
            "k={k} total weight {total}, maximum per profile {max}, at least {count} profiles"
        );
    }
}

#[test]
fn nine_bounds() {
    for (i, n) in [4, 8, 9, 9, 10, 10, 10].into_iter().enumerate() {
        assert_eq!(bound(i as u32 + 1).2, n);
    }
}

// Check the parallel-reply bound from THREE-LINES.md against every
// continuation off the reply row, even those that would actually lose.
#[test]
fn parallel_reply_sizes() {
    let lines = axes();
    for k in 1u32..9 {
        let a = (1u128 << k) - 1;
        let mut sizes = BTreeMap::<Profile, u16>::new();
        for m in 4u32..=9 {
            if m.abs_diff(k) <= 1 {
                continue;
            }
            // Up to column permutations only the overlap matters.
            for t in (m + k).saturating_sub(9)..=m.min(k) {
                if k == 2 && t != 2 {
                    continue;
                }
                let b = (((1u128 << t) - 1) | (((1u128 << (m - t)) - 1) << k)) << 9;
                for line in lines {
                    let live = line & !(a | b);
                    let mut c = live;
                    while c != 0 {
                        if c & !lines[1] != 0 {
                            let set = sizes.entry(profile(a | b | c, &lines)).or_default();
                            *set |= 1 << m;
                            assert!(set.count_ones() <= if k == 1 { 4 } else { 2 });
                        }
                        c = (c - 1) & live;
                    }
                }
            }
        }
    }
}
