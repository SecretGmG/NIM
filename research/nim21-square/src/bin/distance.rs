//! Minimax number of unrestricted replies before a fixed pairing takes over.
use nim21_square::{labelled_nimbers, lines, moves, pairing::has_pairing};
use std::collections::HashMap;

struct Analysis {
    n: usize,
    lines: Vec<u64>,
    values: Vec<u8>,
    distance: HashMap<u64, u8>,
}

impl Analysis {
    // Row/column sorting only relabels cells. Identical keys can share values.
    fn key(&self, mut b: u64) -> u64 {
        let mut rows = [0; 5];
        let mask = (1 << self.n) - 1;
        for _ in 0..3 {
            for (r, row) in rows[..self.n].iter_mut().enumerate() {
                *row = (b >> (r * self.n)) & mask;
            }
            rows[..self.n].sort_unstable();
            b = 0;
            for (r, &row) in rows[..self.n].iter().enumerate() {
                for c in 0..self.n {
                    b |= ((row >> c) & 1) << (c * self.n + r);
                }
            }
        }
        b
    }

    fn distance(&mut self, p: u64) -> u8 {
        let p = self.key(p);
        if let Some(&d) = self.distance.get(&p) {
            return d;
        }
        assert_eq!(self.values[p as usize], 0);
        let mut worst = 0;
        if !has_pairing(p, &self.lines) {
            let options: Vec<_> = moves(p, &self.lines).map(|m| p ^ m).collect();
            for option in options {
                worst = worst.max(self.best_reply(option).0);
            }
        }
        self.distance.insert(p, worst);
        worst
    }

    fn best_reply(&mut self, n: u64) -> (u8, u64) {
        let replies: Vec<_> = moves(n, &self.lines)
            .filter(|&m| self.values[(n ^ m) as usize] == 0)
            .collect();
        replies
            .into_iter()
            .map(|m| (1 + self.distance(n ^ m), m))
            .min()
            .expect("N must have a P option")
    }
}

fn main() {
    for n in [3, 5] {
        let mut analysis = Analysis {
            n,
            lines: lines(n, n),
            values: labelled_nimbers(n, n),
            distance: HashMap::new(),
        };
        let full = (1 << (n * n)) - 1;
        println!(
            "{n}x{n} worst-case replies to a fixed pairing: {}",
            analysis.distance(full)
        );
        for k in 1..=n {
            let (d, m) = analysis.best_reply(full ^ ((1 << k) - 1));
            let coords: Vec<_> = (0..n * n)
                .filter(|i| m & (1 << i) != 0)
                .map(|i| (i / n + 1, i % n + 1))
                .collect();
            println!("k={k} replies={d} first response={coords:?}");
        }
    }
}
