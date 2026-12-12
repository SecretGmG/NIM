//! Can a winning strategy on the n×n square keep a pattern score at zero on
//! every position it hands over? Scores are the five degree-six candidates
//! of PATTERNS.md, lifted by counting the same shapes.
//!
//! `sustain N first` lists, for each opening of k cells in one row, the
//! winning replies up to row and column permutation and how many of them
//! give each score zero. `sustain N 3 4` checks whether scores 3 and 4 can
//! be kept at zero for the whole game. Run from this directory: it reads
//! `results/polynomial.txt`.
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use rayon::prelude::*;
use rustc_hash::FxHashMap;
use taking_game::{Evaluator, Nodes, Position};

// ----- boards up to 8×8 in a u64, row r in byte r -----
fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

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

/// Sort rows and columns to a fixed point, from both orientations. Equal
/// keys mean equivalent boards; equivalent boards may get different keys.
fn sort_fix(board: u64) -> u64 {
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

const SHARDS: usize = 512;
struct Memo<V>(Vec<Mutex<FxHashMap<u64, V>>>);
impl<V: Copy> Memo<V> {
    fn new() -> Self {
        Self((0..SHARDS).map(|_| Mutex::default()).collect())
    }
    fn shard(&self, k: u64) -> &Mutex<FxHashMap<u64, V>> {
        &self.0[(mix(k) as usize) % SHARDS]
    }
    fn get(&self, k: u64) -> Option<V> {
        self.shard(k).lock().unwrap().get(&k).copied()
    }
    fn put(&self, k: u64, v: V) {
        self.shard(k).lock().unwrap().insert(k, v);
    }
    fn len(&self) -> usize {
        self.0.iter().map(|s| s.lock().unwrap().len()).sum()
    }
}

// ----- scores, ported from polynomial_audit.rs -----
type Patterns = HashMap<(usize, usize), Vec<(u32, u8)>>;

fn next_permutation(p: &mut [usize; 5]) -> bool {
    let Some(i) = (0..4).rev().find(|&i| p[i] < p[i + 1]) else {
        return false;
    };
    let j = (i + 1..5).rev().find(|&j| p[i] < p[j]).unwrap();
    p.swap(i, j);
    p[i + 1..].reverse();
    true
}
fn orbit(b: u32) -> HashSet<u32> {
    let cells: Vec<_> = (0..25)
        .filter(|i| b >> i & 1 == 1)
        .map(|i| (i / 5, i % 5))
        .collect();
    let mut set = HashSet::new();
    let mut rows = [0, 1, 2, 3, 4];
    loop {
        let mut cols = [0, 1, 2, 3, 4];
        loop {
            let (mut a, mut t) = (0u32, 0u32);
            for &(r, c) in &cells {
                a |= 1 << (5 * rows[r] + cols[c]);
                t |= 1 << (5 * cols[c] + rows[r]);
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
fn patterns(polys: &[Vec<u32>]) -> Patterns {
    let mut by_size: HashMap<(usize, usize), HashMap<u32, u8>> = HashMap::new();
    for (j, terms) in polys.iter().enumerate() {
        for &m in terms {
            for copy in orbit(m) {
                let rows: Vec<_> = (0..5).filter(|&r| (copy >> (5 * r)) & 31 != 0).collect();
                let cols: Vec<_> = (0..5).filter(|&c| (copy >> c) & 0x108421 != 0).collect();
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
        .into_iter()
        .map(|(k, v)| (k, v.into_iter().collect()))
        .collect()
}
/// Bit j: parity of score j, for a board of side n given by its holes
/// (stride n).
fn score(n: usize, holes: u64, patterns: &Patterns) -> u8 {
    let mut value = 0;
    let mut configs: Vec<u32> = Vec::new();
    for (&(h, w), terms) in patterns {
        if h > n || w > n {
            continue;
        }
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

// ----- the game on an n×n board, cells at n*r + c -----
struct Shared {
    eval: Evaluator,
    p: Memo<bool>,
    scores: Memo<u8>,
}

struct Game<'a> {
    n: usize,
    lines: Vec<u64>,
    shared: &'a Shared,
    patterns: Patterns,
    which: u8,
    good: Memo<bool>,
    reply: Memo<bool>,
    fail_depth: AtomicUsize,
}

impl Game<'_> {
    fn key(&self, b: u64) -> u64 {
        let n = self.n;
        let wide = (0..n).fold(0u64, |w, r| {
            w | ((b >> (n * r)) & ((1 << n) - 1)) << (8 * r)
        });
        sort_fix(wide)
    }
    fn moves(&self, b: u64) -> Vec<(u64, u64)> {
        // Children with their keys, one per key.
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for &line in &self.lines {
            let on = b & line;
            let mut take = on;
            while take != 0 {
                let child = b & !take;
                let k = self.key(child);
                if seen.insert(k) {
                    out.push((child, k));
                }
                take = (take - 1) & on;
            }
        }
        out
    }
    fn is_p(&self, b: u64, k: u64) -> bool {
        if let Some(v) = self.shared.p.get(k) {
            return v;
        }
        let lines = self
            .lines
            .iter()
            .map(|&l| Nodes::from(l & b))
            .filter(|&l| l != 0);
        let v = self
            .shared
            .eval
            .has_nimber(&Position::new(lines).parts(), 0);
        self.shared.p.put(k, v);
        v
    }
    fn zero_score(&self, b: u64, k: u64) -> bool {
        let s = match self.shared.scores.get(k) {
            Some(s) => s,
            None => {
                let full = (1u64 << (self.n * self.n)) - 1;
                let s = score(self.n, full ^ b, &self.patterns);
                self.shared.scores.put(k, s);
                s
            }
        };
        s & self.which == 0
    }
    /// `b` is a P board with score zero: can every attack be answered?
    fn good(&self, b: u64, k: u64, depth: usize) -> bool {
        if let Some(v) = self.good.get(k) {
            return v;
        }
        let v = self
            .moves(b)
            .par_iter()
            .all(|&(x, kx)| self.answer(x, kx, depth + 1));
        self.good.put(k, v);
        v
    }
    /// `x` is an N board: is there a reply to a good board?
    fn answer(&self, x: u64, k: u64, depth: usize) -> bool {
        if let Some(v) = self.reply.get(k) {
            return v;
        }
        let v = self.moves(x).into_iter().any(|(y, ky)| {
            self.is_p(y, ky) && self.zero_score(y, ky) && self.good(y, ky, depth + 1)
        });
        if !v {
            self.fail_depth.fetch_min(depth, Relaxed);
        }
        self.reply.put(k, v);
        v
    }
}

fn main() {
    let n: usize = std::env::args().nth(1).unwrap().parse().unwrap();
    let first = std::env::args().nth(2).as_deref() == Some("first");
    let which: Vec<usize> = if first {
        vec![]
    } else {
        std::env::args()
            .skip(2)
            .map(|a| a.parse().unwrap())
            .collect()
    };
    let text = std::fs::read_to_string("results/polynomial.txt").unwrap();
    let polys: Vec<Vec<u32>> = text
        .lines()
        .filter_map(|l| l.split_once("hex: "))
        .map(|(_, t)| {
            t.split_whitespace()
                .map(|m| u32::from_str_radix(m, 16).unwrap())
                .collect()
        })
        .collect();
    assert_eq!(polys.len(), 5);
    let patterns = patterns(&polys);
    let full = (1u64 << (n * n)) - 1;
    println!(
        "full {n}x{n} scores (bit j = score j+1 odd): {:05b}",
        score(n, 0, &patterns)
    );
    let shared = Shared {
        eval: Evaluator::new(),
        p: Memo::new(),
        scores: Memo::new(),
    };
    if first {
        // For each opening (k cells of row 0): winning replies by score parity.
        let mut lines = Vec::new();
        for r in 0..n {
            lines.push(((1u64 << n) - 1) << (n * r));
        }
        for c in 0..n {
            lines.push((0..n).fold(0, |m, r| m | 1 << (n * r + c)));
        }
        let game = Game {
            n,
            lines,
            shared: &shared,
            patterns: patterns.clone(),
            which: 0,
            good: Memo::new(),
            reply: Memo::new(),
            fail_depth: AtomicUsize::new(usize::MAX),
        };
        for k in 1..=n {
            let x = full & !((1u64 << k) - 1);
            let mut zero = [0usize; 5];
            let mut wins = 0;
            for (y, ky) in game.moves(x) {
                if !game.is_p(y, ky) {
                    continue;
                }
                wins += 1;
                let sc = score(n, full ^ y, &patterns);
                for (j, count) in zero.iter_mut().enumerate() {
                    if sc >> j & 1 == 0 {
                        *count += 1;
                    }
                }
            }
            println!("k={k}: {wins} winning reply classes; zero under scores 1..5: {zero:?}");
        }
        return;
    }
    for j in which {
        let mut lines = Vec::new();
        for r in 0..n {
            lines.push(((1u64 << n) - 1) << (n * r));
        }
        for c in 0..n {
            lines.push((0..n).fold(0, |m, r| m | 1 << (n * r + c)));
        }
        let game = Game {
            n,
            lines,
            shared: &shared,
            patterns: patterns.clone(),
            which: 1 << (j - 1),
            good: Memo::new(),
            reply: Memo::new(),
            fail_depth: AtomicUsize::new(usize::MAX),
        };
        let start = Instant::now();
        let kf = game.key(full);
        let ok = game.zero_score(full, kf) && game.is_p(full, kf) && game.good(full, kf, 0);
        let fd = game.fail_depth.load(Relaxed);
        println!(
            "score {j}: sustainable on {n}x{n}: {ok} ({:.1}s; {} good boards, {} attacks, {} scored; shallowest unanswerable attack at ply {})",
            start.elapsed().as_secs_f64(),
            game.good.len(),
            game.reply.len(),
            shared.scores.len(),
            if fd == usize::MAX {
                "-".into()
            } else {
                fd.to_string()
            }
        );
    }
}
