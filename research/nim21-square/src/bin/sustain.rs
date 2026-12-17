//! Can a winning strategy on the n×n square keep a pattern score at zero on
//! every position it hands over? Scores are the five degree-six candidates
//! of PATTERNS.md, lifted by counting the same shapes.
//!
//! `sustain N first` lists, for each opening of k cells in one row, the
//! winning replies up to row and column permutation and how many of them
//! give each score zero. `sustain N 3 4` checks whether scores 3 and 4 can
//! be kept at zero for the whole game. Run from this directory: it reads
//! `results/polynomial.txt`.
use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use nim21_square::byte_board::{sort_fix, widen};
use nim21_square::scores::{Patterns, parse_polynomials, patterns, score};
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use taking_game::{Evaluator, Nodes, Position};

fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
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
        sort_fix(widen(b, self.n))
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

const USAGE: &str = "usage: sustain N first | sustain N SCORE... (N in 1..=7, SCORE in 1..=5)";

enum Query {
    First,
    Scores(Vec<usize>),
}

fn parse(args: &[String]) -> Result<(usize, Query), String> {
    let n = args
        .first()
        .and_then(|a| a.parse().ok())
        .filter(|n| (1..=7).contains(n))
        .ok_or("expected a side N in 1..=7")?;
    let rest = &args[1..];
    if rest.first().map(String::as_str) == Some("first") {
        return Ok((n, Query::First));
    }
    let which = rest
        .iter()
        .map(|a| a.parse().ok().filter(|j| (1..=5).contains(j)))
        .collect::<Option<Vec<usize>>>()
        .ok_or("scores are numbered 1 through 5")?;
    Ok((n, Query::Scores(which)))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (n, query) = parse(&args).unwrap_or_else(|e| {
        eprintln!("{e}\n{USAGE}");
        std::process::exit(2)
    });
    let text = std::fs::read_to_string("results/polynomial.txt")
        .expect("run from research/nim21-square: cannot read results/polynomial.txt");
    let polys = parse_polynomials(&text);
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
    let game = |which: u8| Game {
        n,
        lines: nim21_square::lines(n, n),
        shared: &shared,
        patterns: patterns.clone(),
        which,
        good: Memo::new(),
        reply: Memo::new(),
        fail_depth: AtomicUsize::new(usize::MAX),
    };
    let which = match query {
        Query::Scores(which) => which,
        Query::First => {
            // For each opening (k cells of row 0): winning replies by score parity.
            let game = game(0);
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
    };
    for j in which {
        let game = game(1 << (j - 1));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line() {
        let parse = |a: &[&str]| parse(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert!(matches!(parse(&["7", "first"]), Ok((7, Query::First))));
        assert!(matches!(parse(&["5", "1", "5"]), Ok((5, Query::Scores(v))) if v == [1, 5]));
        for bad in [
            &[][..],
            &["8", "1"],
            &["0"],
            &["5", "0"],
            &["5", "6"],
            &["5", "x"],
        ] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }
}
