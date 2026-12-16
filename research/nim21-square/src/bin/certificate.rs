//! Generate the untrusted witnesses for NimSquare.Five. The Lean checker
//! validates each attack and reply directly against the rules of Nim21.
use std::collections::{BTreeSet, HashMap};
use taking_game::{Builder, Evaluator, Nodes, Position};

const SIDE: usize = 5;
const FULL: u32 = (1 << 25) - 1;
type Order = [usize; SIDE];

fn transpose(b: u32) -> u32 {
    (0..25).fold(0, |t, i| t | ((b >> i) & 1) << (5 * (i % 5) + i / 5))
}

fn masks() -> Vec<u32> {
    let rows: Vec<_> = (0..5)
        .flat_map(|r| (1..32).map(move |s| s << (5 * r)))
        .collect();
    rows.iter()
        .copied()
        .chain(rows.iter().copied().map(transpose))
        .collect()
}

fn orders() -> Vec<Order> {
    (0..120)
        .map(|mut k| {
            let mut p = [0, 1, 2, 3, 4];
            for i in 0..4 {
                p.swap(i, i + k % (5 - i));
                k /= 5 - i;
            }
            p
        })
        .collect()
}

fn permute_rows(b: u32, p: Order) -> u32 {
    p.iter()
        .enumerate()
        .fold(0, |a, (i, j)| a | ((b >> (5 * j)) & 31) << (5 * i))
}

struct Search {
    eval: Evaluator,
    full: Position,
    masks: Vec<u32>,
    perms: Vec<Order>,
    // Map a labelled P position to its representative, orientation and permutations.
    known: HashMap<u32, u32>,
    boards: Vec<u32>,
    proofs: Vec<Vec<u32>>,
}

impl Search {
    fn new() -> Self {
        Self {
            eval: Evaluator::new(),
            full: Builder::rect(5, 5).build(),
            masks: masks(),
            perms: orders(),
            known: HashMap::new(),
            boards: Vec::new(),
            proofs: Vec::new(),
        }
    }

    fn register(&mut self, b: u32) {
        let index = self.boards.len() as u32;
        assert!(index < 256);
        self.boards.push(b);
        for (rot, view) in [b, transpose(b)].into_iter().enumerate() {
            for (r, &p) in self.perms.iter().enumerate() {
                let a = transpose(permute_rows(view, p));
                for (c, &q) in self.perms.iter().enumerate() {
                    let x = transpose(permute_rows(a, q));
                    let code = (index << 15) | ((rot as u32) << 14) | ((r as u32) << 7) | c as u32;
                    self.known.entry(x).or_insert(code);
                }
            }
        }
    }

    fn losing(&self, b: u32) -> bool {
        let position = self.full.play(Nodes::from(FULL ^ b));
        self.eval.has_nimber(&position.parts(), 0)
    }

    // Reuse known representatives before asking the solver for another one.
    fn reply(&mut self, b: u32) -> u32 {
        let mut candidate = None;
        for (j, &m) in self.masks.iter().enumerate() {
            if m & b != m {
                continue;
            }
            let child = b ^ m;
            if let Some(&code) = self.known.get(&child) {
                return (code << 9) | j as u32;
            }
            if candidate.is_none() && self.losing(child) {
                candidate = Some((child, j));
            }
        }
        let (child, j) = candidate.expect("unanswerable attack");
        self.register(child);
        (self.known[&child] << 9) | j as u32
    }

    fn complete(&mut self) {
        while self.proofs.len() < self.boards.len() {
            let b = self.boards[self.proofs.len()];
            let mut replies = Vec::new();
            for i in 0..self.masks.len() {
                let m = self.masks[i];
                if m & b == m {
                    replies.push(self.reply(b ^ m));
                }
            }
            self.proofs.push(replies);
        }
    }
}

// Expand every labelled defence, so the kernel needs no isomorphism
// search. On a reply to P store a continuation. Otherwise store a move
// to a proven book position that refutes the reply.
struct Step {
    board: u32,
    attack: usize,
    words: Vec<u32>,
}

fn forcing_line(s: &mut Search) -> (Vec<Vec<Step>>, Vec<u32>) {
    let mut current = BTreeSet::from([FULL]);
    let mut layers = Vec::new();
    for (take, answer) in [(3, 5), (5, 2), (2, 1), (1, 1)] {
        let mut next = BTreeSet::new();
        let mut layer = Vec::new();
        for board in current {
            let attack = s
                .masks
                .iter()
                .position(|&a| {
                    a & board == a
                        && a.count_ones() == take
                        && s.masks.iter().any(|&r| {
                            r & (board ^ a) == r
                                && r.count_ones() == answer
                                && s.losing(board ^ a ^ r)
                        })
                })
                .unwrap();
            let after = board ^ s.masks[attack];
            let mut words = Vec::new();
            for i in 0..s.masks.len() {
                let r = s.masks[i];
                if r & after != r {
                    continue;
                }
                let child = after ^ r;
                if s.losing(child) {
                    assert_eq!(r.count_ones(), answer);
                    next.insert(child);
                    words.push(0);
                } else {
                    words.push(s.reply(child));
                }
            }
            layer.push(Step {
                board,
                attack,
                words,
            });
        }
        layers.push(layer);
        current = next;
    }
    let mut target = Search::new();
    target.register(3 | (1 << 5) | (2 << 10) | (4 << 15));
    (layers, current.iter().map(|b| target.known[b]).collect())
}

fn main() {
    let mut search = Search::new();
    search.register(FULL);
    search.register(FULL ^ 6 ^ (1 << 5) ^ (1 << 10));
    search.complete();
    let (layers, ends) = forcing_line(&mut search);
    // Refuting an off-strategy defence may require additional book entries.
    search.complete();
    eprintln!(
        "{} representatives, {} replies",
        search.boards.len(),
        search.proofs.iter().map(Vec::len).sum::<usize>()
    );
    println!("import NimSquare.Certificate\n");
    println!("/-!\n# Generated by src/bin/certificate.rs\n");
    println!(
        "Each line encodes one board's replies. See NimSquare.Certificate for the format.\n-/\n"
    );
    println!("namespace NimSquare.Five\n");
    println!("set_option linter.style.longLine false\n");
    print!("def book : ℕ := 0x");
    for &b in search.boards.iter().rev() {
        print!("{b:07x}");
    }
    println!("\n\ndef witnesses : List ℕ := [");
    for (i, proof) in search.proofs.iter().enumerate() {
        print!("  0x1");
        for &reply in proof {
            print!("{reply:08x}");
        }
        println!(
            "{}",
            if i + 1 == search.proofs.len() {
                "]"
            } else {
                ","
            }
        );
    }
    for (i, layer) in layers.iter().enumerate() {
        println!("\ndef layer{i} : List (ℕ × ℕ × ℕ) := [");
        for (j, step) in layer.iter().enumerate() {
            print!("  (0x{:x}, {}, 0x1", step.board, step.attack);
            for w in &step.words {
                print!("{w:08x}");
            }
            println!("){}", if j + 1 == layer.len() { "]" } else { "," });
        }
    }
    println!("\ndef ends : List ℕ := {ends:?}");
    println!("\nend NimSquare.Five");
}
