//! Independent all-width certificate check, using whole moves and P bits only.
use nim21_square::multisets::{Multisets, P};

const H: usize = 12;
const Z: usize = 16;
const HP: usize = 8;
const ZP: usize = 24;
const GAP: i32 = 10;
const RIM: i32 = GAP + 4;
const LIMIT: usize = (GAP + RIM) as usize;

#[derive(Clone, Copy)]
struct Extra {
    core: usize,
    x: usize,
    y: usize,
    z: usize,
}

fn encode(a: [usize; 4]) -> usize {
    a.into_iter().rev().fold(0, |i, n| 4 * i + n)
}
fn decode(i: usize) -> [usize; 4] {
    std::array::from_fn(|k| (i >> (2 * k)) & 3)
}
fn index(h: usize, z: usize, d: i32) -> usize {
    ((h * (Z + ZP) + z) * (2 * GAP + 1) as usize) + (d + GAP) as usize
}
fn fold(i: usize, limit: usize, p: usize) -> usize {
    if i < limit {
        i
    } else {
        limit + (i - limit) % p
    }
}

struct Audit {
    p: Vec<Vec<bool>>,
    // All possible selections of marked cells on the two unrestricted rows.
    first: Vec<Vec<usize>>,
    second: Vec<Vec<usize>>,
    // Every nonempty third-row move and every move in a marked column.
    short: Vec<Vec<Extra>>,
}
impl Audit {
    fn new() -> Self {
        let seed = Multisets::<8>::new(2 * (H + HP - 1) + GAP as usize + Z + ZP - 1 + 3, 3);
        let mut a = Self {
            p: vec![vec![]; 256],
            first: vec![vec![]; 256],
            second: vec![vec![]; 256],
            short: vec![vec![]; 256],
        };
        for id in 0..256 {
            let core = decode(id);
            if core.iter().sum::<usize>() > 3 {
                continue;
            }
            let mut lookup = Vec::new();
            for h in 0..H + HP {
                for z in 0..Z + ZP {
                    for d in -GAP..=GAP {
                        let x = h + d.max(0) as usize;
                        let y = h + (-d).max(0) as usize;
                        lookup.push(
                            seed.state(&[0, x, y, z, core[0], core[1], core[2], core[3]]) & P != 0,
                        );
                    }
                }
            }
            a.p[id] = lookup;
            let marked: Vec<usize> = (0..4)
                .flat_map(|t| std::iter::repeat_n(4 + t, core[t]))
                .collect();
            // Choose actual subsets of up to three labelled marked columns.
            for row_bit in [1, 2, 4] {
                for pick in 0..1usize << marked.len() {
                    let mut next = core;
                    let mut added = [0; 4];
                    let mut valid = true;
                    for (j, &from) in marked.iter().enumerate() {
                        if pick & (1 << j) == 0 {
                            continue;
                        }
                        if from & row_bit == 0 {
                            valid = false;
                            break;
                        }
                        next[from - 4] -= 1;
                        let to = from - row_bit;
                        if to >= 4 {
                            next[to - 4] += 1;
                        } else {
                            added[to] += 1;
                        }
                    }
                    if !valid {
                        continue;
                    }
                    let dest = encode(next);
                    match row_bit {
                        1 => a.first[id].push(dest),
                        2 => a.second[id].push(dest),
                        _ if pick != 0 => a.short[id].push(Extra {
                            core: dest,
                            x: added[1],
                            y: added[2],
                            z: added[3],
                        }),
                        _ => (),
                    }
                }
            }
            for &from in &marked {
                for to in 0..from {
                    if to & from != to {
                        continue;
                    }
                    let mut next = core;
                    next[from - 4] -= 1;
                    if to >= 4 {
                        next[to - 4] += 1;
                    }
                    a.short[id].push(Extra {
                        core: encode(next),
                        x: usize::from(to == 1),
                        y: usize::from(to == 2),
                        z: usize::from(to == 3),
                    });
                }
            }
            a.first[id].sort_unstable();
            a.first[id].dedup();
            a.second[id].sort_unstable();
            a.second[id].dedup();
        }
        a
    }
    fn is_p(&self, x: usize, y: usize, z: usize, id: usize) -> bool {
        let d = x as i32 - y as i32;
        d.abs() <= GAP && self.p[id][index(fold(x.min(y), H, HP), fold(z, Z, ZP), d)]
    }
    fn row_can_win(&self, x: usize, y: usize, z: usize, id: usize, first: bool) -> bool {
        let (big, other, dests) = if first {
            (x, y, &self.first[id])
        } else {
            (y, x, &self.second[id])
        };
        // Every private or double column hit reduces the signed difference by one.
        let diff = big as i32 - other as i32;
        if diff < -GAP {
            return false;
        }
        let largest = (diff + GAP) as usize;
        let smallest = (diff - GAP).max(0) as usize;
        for &dest in dests {
            for shared in 0..=z.min(largest) {
                let lo = smallest
                    .saturating_sub(shared)
                    .max(usize::from(shared == 0 && id == dest));
                for private in lo..=big.min(largest - shared) {
                    let (u, v) = (big - private, other + shared);
                    let (a, b) = if first { (u, v) } else { (v, u) };
                    if self.is_p(a, b, z - shared, dest) {
                        return true;
                    }
                }
            }
        }
        false
    }
    fn wins(&self, x: usize, y: usize, z: usize, id: usize) -> bool {
        self.row_can_win(x, y, z, id, true)
            || self.row_can_win(x, y, z, id, false)
            || (z > 0 && self.is_p(x, y, z - 1, id))
            || self.short[id]
                .iter()
                .any(|m| self.is_p(x + m.x, y + m.y, z + m.z, m.core))
    }
}
fn main() {
    let a = Audit::new();
    let mut checked = 0;
    for id in 0..256 {
        if a.p[id].is_empty() {
            continue;
        }
        for h in 0..H + LIMIT + HP {
            for d in -RIM..=RIM {
                for z in 0..Z + LIMIT + ZP {
                    let (x, y) = (h + d.max(0) as usize, h + (-d).max(0) as usize);
                    assert_ne!(
                        a.is_p(x, y, z, id),
                        a.wins(x, y, z, id),
                        "invalid P set at {x},{y},{z},{id}"
                    );
                    checked += 1;
                }
            }
        }
    }
    println!("{checked} whole-move kernel checks passed. No row-reachability flags used.");
}
