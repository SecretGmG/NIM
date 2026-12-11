//! Independent bottom-up minimax and pairing check on labelled boards.
//! Vertices here are lines, not cells. Edges are occupied cells.
use nim21_square::{lines, moves, pairing::has_pairing};

fn graph_pairing(board: u64, n: usize) -> bool {
    if board.count_ones() % 2 == 1 {
        return false;
    }
    let mut graph = [0u16; 14];
    let mut active = 0u16;
    let mut live = board;
    while live != 0 {
        let cell = live.trailing_zeros() as usize;
        live &= live - 1;
        let r = cell / n;
        let c = n + cell % n;
        graph[r] |= 1 << c;
        graph[c] |= 1 << r;
        active |= (1 << r) | (1 << c);
    }
    fn solve(free: u16, graph: &[u16; 14], map: &mut [usize; 14]) -> bool {
        if free == 0 {
            return true;
        }
        let a = free.trailing_zeros() as usize;
        let rest = free ^ (1 << a);
        let mut candidates = rest & !graph[a];
        while candidates != 0 {
            let b = candidates.trailing_zeros() as usize;
            candidates &= candidates - 1;
            if graph[a].count_ones() != graph[b].count_ones() {
                continue;
            }
            if (0..14).any(|i| map[i] < 14 && ((graph[a] >> i) ^ (graph[b] >> map[i])) & 1 != 0) {
                continue;
            }
            map[a] = b;
            map[b] = a;
            if solve(rest ^ (1 << b), graph, map) {
                return true;
            }
            map[a] = 14;
            map[b] = 14;
        }
        false
    }
    // Each vertex degree must occur an even number of times among active vertices.
    let parity = graph
        .iter()
        .filter(|&&v| v != 0)
        .fold(0u16, |p, v| p ^ (1 << v.count_ones()));
    parity == 0 && active.count_ones().is_multiple_of(2) && solve(active, &graph, &mut [14; 14])
}

// Signed code: a P state of distance d has code -(d+1), an N state has
// positive code = least replies including the next winning move.
fn verify_depth(n: usize, expected: &[i8]) {
    let mut code = vec![-1i8; 1 << (n * n)];
    let masks = lines(n, n);
    for b in 1..code.len() {
        let mut fastest = i8::MAX;
        let mut slowest = 0;
        for m in moves(b as u64, &masks) {
            let child = code[b ^ m as usize];
            if child < 0 {
                fastest = fastest.min(-child);
            } else {
                slowest = slowest.max(child);
            }
        }
        code[b] = if fastest < i8::MAX {
            fastest
        } else if graph_pairing(b as u64, n) {
            -1
        } else {
            -1 - slowest
        };
    }
    let full = code.len() - 1;
    let measured: Vec<_> = (1..=n).map(|k| code[full ^ ((1 << k) - 1)]).collect();
    assert_eq!(measured, expected);
    assert_eq!(code[full], -1 - expected.iter().max().unwrap());
    println!(
        "{n}x{n}: all {} labelled positions evaluated; opening distances {measured:?}",
        code.len()
    );
}

fn verify_two_rows() {
    use nim21_square::labelled_nimbers;
    for (r, c) in [(2, 7), (4, 4), (4, 6), (6, 4)] {
        let v = labelled_nimbers(r, c);
        let mask = (1usize << c) - 1;
        let body = (v.len() - 1) ^ ((1 << (2 * c)) - 1);
        for a in 0..=mask {
            for b in 0..=mask {
                let expected =
                    a.count_ones() == b.count_ones() && (a & b).count_ones().is_multiple_of(2);
                assert_eq!(v[body | a | (b << c)] == 0, expected);
            }
        }
        println!(
            "two exceptional rows: {r}x{c}, all {} assignments agree",
            (mask + 1) * (mask + 1)
        );
    }
}
// Representatives of second moves after a row-0 opening in columns 0..k.
// Within each unaffected class the line labels can be permuted arbitrarily.
fn second_moves(n: usize, k: usize) -> Vec<u64> {
    let low = |bits| (1u64 << bits) - 1;
    let mut result = Vec::new();
    for i in 1..=n - k {
        result.push(low(i) << k);
    }
    for i in 0..=k {
        for j in 0..=n - k {
            if i + j > 0 {
                result.push((low(i) | low(j) << k) << n);
            }
        }
    }
    for col in [0, k] {
        for i in 0..n {
            let below = (1..=i).fold(0, |s, r| s | (1 << (n * r + col)));
            if i > 0 {
                result.push(below);
            }
            if col == k {
                result.push(below | (1 << col));
            }
        }
    }
    result
}
fn verify_four_moves(n: usize) {
    let masks = lines(n, n);
    let full = (1u64 << (n * n)) - 1;
    let mut count = 0;
    for k in 1..=n - 2 {
        let first = full ^ ((1 << k) - 1);
        for second in second_moves(n, k) {
            assert!(moves(first, &masks).any(|m| m == second));
            let b = first ^ second;
            let mut candidates: Vec<_> = masks.iter().map(|&l| b & l).filter(|&m| m != 0).collect();
            candidates.extend((0..n * n).map(|i| 1 << i).filter(|&bit| b & bit != 0));
            assert!(
                candidates.into_iter().any(|m| {
                    let c = b ^ m;
                    graph_pairing(c, n)
                        || moves(c, &masks).all(|reply| !graph_pairing(c ^ reply, n))
                }),
                "no third-move witness for n={n}, k={k}, removed={second:x}"
            );
            count += 1;
        }
    }
    println!(
        "{n}x{n}: no forced pairing by move four for k=1..{} ({count} representative second moves, with duplicates).",
        n - 2
    );
}
fn main() {
    let masks = lines(4, 4);
    for b in 0..1 << 16 {
        assert_eq!(
            graph_pairing(b, 4),
            has_pairing(b, &masks),
            "4x4 mask {b:x}"
        );
    }
    println!("Cell and line pairing searches agree on all 65,536 labelled 4x4 boards.");
    verify_depth(3, &[2, 1, 1]);
    verify_depth(5, &[9, 8, 7, 1, 1]);
    verify_two_rows();
    verify_four_moves(5);
    verify_four_moves(7);
}
