//! Parities of counts of small cell patterns. Enumerate every polynomial
//! invariant under exchanging rows, columns, and the two board axes.
use nim21_square::{lines, moves};
use std::collections::{BTreeMap, HashMap};

fn sorted_rows(b: u32, n: usize) -> u32 {
    let mut rows = [0u32; 5];
    let mask = (1 << n) - 1;
    for (i, row) in rows[..n].iter_mut().enumerate() {
        *row = (b >> (n * i)) & mask;
    }
    rows[..n].sort_unstable();
    rows[..n].iter().rev().fold(0, |t, r| (t << n) | r)
}
fn transpose(b: u32, n: usize) -> u32 {
    let mut t = 0;
    for i in 0..n * n {
        t |= ((b >> i) & 1) << (i % n * n + i / n);
    }
    t
}
fn permute(p: &mut [usize], i: usize, f: &mut impl FnMut(&[usize])) {
    if i == p.len() {
        f(p);
        return;
    }
    for j in i..p.len() {
        p.swap(i, j);
        permute(p, i + 1, f);
        p.swap(i, j);
    }
}
struct Shapes {
    n: usize,
    permutations: Vec<Vec<u32>>,
    labels: HashMap<u32, usize>,
    representatives: Vec<u32>,
}
impl Shapes {
    fn new(n: usize) -> Self {
        assert!((3..=5).contains(&n));
        let mut permutations = Vec::new();
        permute(&mut (0..n).collect::<Vec<_>>(), 0, &mut |p| {
            permutations.push(
                (0..1u32 << n)
                    .map(|r| {
                        p.iter()
                            .enumerate()
                            .fold(0, |s, (i, &j)| s | ((r >> i & 1) << j))
                    })
                    .collect(),
            );
        });
        Self {
            n,
            permutations,
            labels: HashMap::new(),
            representatives: Vec::new(),
        }
    }
    fn id(&mut self, b: u32) -> usize {
        let n = self.n;
        let key = sorted_rows(b, n);
        if let Some(&id) = self.labels.get(&key) {
            return id;
        }
        let id = self.representatives.len();
        self.representatives.push(key);
        for view in [key, transpose(key, n)] {
            for p in &self.permutations {
                let moved = (0..n).fold(0, |s, r| {
                    s | (p[((view >> (r * n)) & ((1 << n) - 1)) as usize] << (r * n))
                });
                self.labels.insert(sorted_rows(moved, n), id);
            }
        }
        id
    }
}
struct Node {
    board: u32,
    children: Vec<usize>,
    signature: u128,
    losing: bool,
}
struct Game {
    lookup: HashMap<u32, usize>,
    n: usize,
    nodes: Vec<Node>,
    types: Vec<u32>,
    full: usize,
}
impl Game {
    fn new(n: usize, degree: u32) -> Self {
        let mut shapes = Shapes::new(n);
        let masks = lines(n, n);
        let full = shapes.id((1 << (n * n)) - 1);
        let mut edges = Vec::new();
        while edges.len() < shapes.representatives.len() {
            let b = shapes.representatives[edges.len()];
            let mut children: Vec<_> = moves(u64::from(b), &masks)
                .map(|m| shapes.id(b ^ m as u32))
                .collect();
            children.sort_unstable();
            children.dedup();
            edges.push(children);
        }
        // Give each type a reproducible representative with the lowest labelled mask.
        let mut type_of = BTreeMap::new();
        let mut monomials = Vec::new();
        for k in 1..=degree {
            let mut m = (1u32 << k) - 1;
            while m < 1 << (n * n) {
                let id = shapes.id(m);
                let idx = type_of.len();
                let &mut (_, bit) = type_of.entry(id).or_insert((m, 1u128 << idx));
                monomials.push((m, bit));
                let low = m.isolate_lowest_one();
                let next = m + low;
                m = next | (((next ^ m) >> 2) / low);
            }
        }
        let mut types = vec![0; type_of.len()];
        for (_, (m, bit)) in type_of {
            types[bit.trailing_zeros() as usize] = m;
        }
        let mut order: Vec<_> = (0..edges.len()).collect();
        order.sort_unstable_by_key(|&i| shapes.representatives[i].count_ones());
        let mut remap = vec![0; order.len()];
        let mut nodes: Vec<Node> = Vec::new();
        for id in order {
            remap[id] = nodes.len();
            let children: Vec<_> = edges[id].iter().map(|&c| remap[c]).collect();
            let losing = children.iter().all(|&c| !nodes[c].losing);
            let b = shapes.representatives[id];
            let signature = monomials
                .iter()
                .filter(|(m, _)| b & m == *m)
                .fold(0, |s, (_, bit)| s ^ bit);
            nodes.push(Node {
                board: b,
                children,
                signature,
                losing,
            });
        }
        let lookup = shapes
            .labels
            .into_iter()
            .map(|(key, id)| (key, remap[id]))
            .collect();
        Self {
            lookup,
            n,
            nodes,
            types,
            full: remap[full],
        }
    }
    fn viable(&self, space: &[u128]) -> Vec<u128> {
        assert!(space.len() <= 25, "exact enumeration dimension too large");
        let limit = 1u128 << space.len();
        let sig: Vec<_> = self
            .nodes
            .iter()
            .map(|b| project(b.signature, space))
            .collect();
        let masks: [u64; 64] = std::array::from_fn(|s| {
            (0..64usize)
                .filter(|k| (k & s).count_ones() % 2 == 0)
                .fold(0, |m, k| m | (1u64 << k))
        });
        let mut flags = vec![0u64; self.nodes.len()];
        let mut answer = Vec::new();
        for start in (0..limit).step_by(64) {
            for (i, b) in self.nodes.iter().enumerate() {
                if b.losing {
                    let low = masks[(sig[i] & 63) as usize];
                    let mut mask = if (start & sig[i]).count_ones() % 2 == 0 {
                        low
                    } else {
                        !low
                    };
                    for &c in &b.children {
                        mask &= flags[c];
                        if mask == 0 {
                            break;
                        }
                    }
                    flags[i] = mask;
                } else {
                    flags[i] = b
                        .children
                        .iter()
                        .filter(|&&c| self.nodes[c].losing)
                        .fold(0, |mask, &c| mask | flags[c]);
                }
            }
            let mut good = flags[self.full];
            while good != 0 {
                let k = start + u128::from(good.trailing_zeros());
                if k < limit {
                    answer.push(lift(k, space));
                }
                good &= good - 1;
            }
        }
        answer
    }
}

fn project(vector: u128, basis: &[u128]) -> u128 {
    basis.iter().enumerate().fold(0, |s, (i, &v)| {
        s | ((((v & vector).count_ones() % 2) as u128) << i)
    })
}
fn lift(coeff: u128, basis: &[u128]) -> u128 {
    basis
        .iter()
        .enumerate()
        .filter(|(i, _)| coeff >> i & 1 != 0)
        .fold(0, |s, (_, v)| s ^ v)
}
fn units(dim: usize) -> Vec<u128> {
    (0..dim).map(|i| 1u128 << i).collect()
}
fn restrict(space: &mut Vec<u128>, equation: u128) {
    let odd = |x: u128| !(x & equation).count_ones().is_multiple_of(2);
    if let Some(i) = space.iter().position(|&v| odd(v)) {
        let pivot = space.swap_remove(i);
        for v in space {
            if odd(*v) {
                *v ^= pivot;
            }
        }
    }
}
fn hull(vectors: impl Iterator<Item = u128>) -> Vec<u128> {
    let mut pivots = [0; 128];
    for mut v in vectors {
        while v != 0 {
            let i = v.trailing_zeros() as usize;
            if pivots[i] == 0 {
                pivots[i] = v;
                break;
            }
            v ^= pivots[i];
        }
    }
    pivots.into_iter().filter(|&v| v != 0).collect()
}
fn mandatory(g: &Game) -> Vec<usize> {
    let words = g.nodes.len().div_ceil(64);
    let mut required = Vec::<Vec<u64>>::new();
    for (i, node) in g.nodes.iter().enumerate() {
        let mut bits = vec![if node.losing { 0 } else { u64::MAX }; words];
        for &c in &node.children {
            if node.losing {
                for (a, b) in bits.iter_mut().zip(&required[c]) {
                    *a |= *b;
                }
            } else if g.nodes[c].losing {
                for (a, b) in bits.iter_mut().zip(&required[c]) {
                    *a &= *b;
                }
            }
        }
        if node.losing {
            bits[i / 64] |= 1 << (i % 64);
        }
        required.push(bits);
    }
    (0..g.nodes.len())
        .filter(|&i| required[g.full][i / 64] >> (i % 64) & 1 == 1)
        .collect()
}
fn play(g: &Game, polynomial: u128, input: &str) {
    let rows: Vec<_> = input.split('/').collect();
    assert!(
        rows.len() == g.n && rows.iter().all(|s| s.len() == g.n),
        "use five rows separated by slashes"
    );
    let board = rows
        .iter()
        .flat_map(|s| s.bytes())
        .enumerate()
        .fold(0u32, |s, (i, c)| {
            let live = match c {
                b'1' | b'#' => true,
                b'0' | b'.' => false,
                _ => panic!("use 0 or 1 for each cell"),
            };
            s | (u32::from(live) << i)
        });
    let id = |b: u32| g.lookup[&sorted_rows(b, g.n)];
    let mut flags: Vec<bool> = Vec::new();
    for node in &g.nodes {
        flags.push(if node.losing {
            (node.signature & polynomial).count_ones().is_multiple_of(2)
                && node.children.iter().all(|&c| flags[c])
        } else {
            node.children.iter().any(|&c| g.nodes[c].losing && flags[c])
        });
    }
    let i = id(board);
    println!(
        "Pattern parity {}.",
        (g.nodes[i].signature & polynomial).count_ones() % 2
    );
    if g.nodes[i].losing {
        println!(
            "Second-player win. The degree-six rule is sustainable from this handover: {}.",
            flags[i]
        );
    } else if flags[i] {
        let take = moves(u64::from(board), &lines(g.n, g.n))
            .find(|&m| {
                let c = id(board ^ m as u32);
                g.nodes[c].losing && flags[c]
            })
            .unwrap();
        let cells: Vec<_> = (0..g.n * g.n)
            .filter(|i| take >> i & 1 != 0)
            .map(|i| (i / g.n + 1, i % g.n + 1))
            .collect();
        println!("Winning reply preserving the rule, one-based coordinates: {cells:?}.");
    } else {
        println!("First-player win. Every winning move gives up this particular rule.");
    }
}
fn main() {
    let n: usize = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "5".into())
        .parse()
        .unwrap();
    let degree: u32 = std::env::args()
        .nth(2)
        .unwrap_or_else(|| "4".into())
        .parse()
        .unwrap();
    assert!((3..=6).contains(&degree));
    let g = Game::new(n, degree);
    let forced = mandatory(&g);
    let unavoidable_rank = hull(forced.iter().map(|&i| g.nodes[i].signature)).len();
    println!(
        "{} unavoidable handover shapes, rank {unavoidable_rank} through degree {degree}.",
        forced.len()
    );
    if std::env::args().any(|x| x == "mandatory") {
        for &i in &forced {
            println!("{:07x} {}", g.nodes[i].board, g.nodes[i].board.count_ones());
        }
    }
    let mut space = units(g.types.len());
    for &i in &forced {
        restrict(&mut space, g.nodes[i].signature);
    }
    println!(
        "{n}x{n}, degree at most {degree}: {} board classes, {} monomial classes, {} candidate bits after mandatory handovers.",
        g.nodes.len(),
        g.types.len(),
        space.len()
    );
    let mut good = g.viable(&space);
    if degree <= 4 {
        let mut plain = g.viable(&units(g.types.len()));
        plain.sort_unstable();
        good.sort_unstable();
        assert_eq!(good, plain);
    }
    println!("{} maintainable polynomials including zero.", good.len());
    good.retain(|&m| m != 0);
    good.sort_unstable_by_key(|&m| (m.count_ones(), m));
    if let Some(input) = std::env::args().nth(3).filter(|s| s.contains('/')) {
        assert!(n == 5 && degree == 6);
        play(&g, good[0], &input);
        return;
    }
    for mask in good.into_iter().take(8) {
        let terms: Vec<_> = g
            .types
            .iter()
            .enumerate()
            .filter(|(i, _)| mask >> i & 1 == 1)
            .map(|(_, m)| format!("{m:x}"))
            .collect();
        println!(
            "Coefficients {mask:x}, labelled monomial representatives in hex: {}",
            terms.join(" ")
        );
    }
}
