//! First-player degree strategy. The horizon counts second-player replies.
use std::{collections::BTreeMap, env};

#[derive(Clone, Copy, Debug)]
enum Axis {
    Row,
    Column,
}
impl Axis {
    fn other(self) -> Self {
        match self {
            Self::Row => Self::Column,
            Self::Column => Self::Row,
        }
    }
    fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone)]
struct Board {
    cells: Vec<Vec<bool>>,
    touched: [Vec<bool>; 2],
}
#[derive(Clone)]
struct Move {
    axis: Axis,
    line: usize,
    take: Vec<usize>,
}
impl Board {
    fn new(n: usize) -> Self {
        Self {
            cells: vec![vec![true; n]; n],
            touched: [vec![false; n], vec![false; n]],
        }
    }
    fn n(&self) -> usize {
        self.cells.len()
    }
    fn live(&self, axis: Axis, line: usize, i: usize) -> bool {
        match axis {
            Axis::Row => self.cells[line][i],
            Axis::Column => self.cells[i][line],
        }
    }
    fn degree(&self, axis: Axis, line: usize) -> usize {
        (0..self.n()).filter(|&i| self.live(axis, line, i)).count()
    }
    fn play(&mut self, m: &Move) {
        assert!(!m.take.is_empty());
        self.touched[m.axis.index()][m.line] = true;
        for &i in &m.take {
            let cell = match m.axis {
                Axis::Row => &mut self.cells[m.line][i],
                Axis::Column => &mut self.cells[i][m.line],
            };
            assert!(*cell);
            *cell = false;
        }
    }
    fn protect(&self, axis: Axis, moves_left: usize, edits: usize) -> Option<Move> {
        let q = moves_left + edits;
        let old = &self.touched[axis.index()];
        let b = self.touched[axis.other().index()]
            .iter()
            .filter(|&&v| v)
            .count();
        let line = old.iter().position(|&v| !v)?;
        let low = b + q + 1;
        let high = self.n().checked_sub(low)?;
        let degrees: Vec<_> = (0..self.n())
            .filter(|&i| old[i])
            .map(|i| self.degree(axis, i))
            .collect();
        let d = (low..=high).find(|&d| degrees.iter().all(|&e| d.abs_diff(e) > q))?;
        let take = (0..self.n())
            .filter(|&i| self.live(axis, line, i))
            .skip(d)
            .collect();
        Some(Move { axis, line, take })
    }
}

fn opening(n: usize, k: usize) -> Board {
    let mut b = Board::new(n);
    b.play(&Move {
        axis: Axis::Row,
        line: 0,
        take: (0..k).collect(),
    });
    b
}

fn size_bound(t: usize, e: usize) -> usize {
    assert!(t > 0);
    2 * t * t + t + 2 + (4 * t - 2) * e
}

// Independent rejection test on the actual graph, without move history.
// If a unique largest component cannot exchange axes, each degree within
// each of its sides must occur an even number of times.
fn rejects_pairing(board: &Board) -> bool {
    let n = board.n();
    let mut seen = vec![false; 2 * n];
    let mut components = Vec::new();
    for start in 0..2 * n {
        if seen[start] {
            continue;
        }
        let mut sides = [Vec::new(), Vec::new()];
        let mut stack = vec![start];
        seen[start] = true;
        while let Some(v) = stack.pop() {
            let (axis, i, off) = if v < n {
                (Axis::Row, v, n)
            } else {
                (Axis::Column, v - n, 0)
            };
            sides[axis.index()].push(i);
            for j in 0..n {
                if board.live(axis, i, j) && !seen[off + j] {
                    seen[off + j] = true;
                    stack.push(off + j);
                }
            }
        }
        let count = sides[0].len() + sides[1].len();
        if count > 1 {
            components.push((count, sides));
        }
    }
    components.sort_unstable_by_key(|c| c.0);
    let Some((size, sides)) = components.pop() else {
        return false;
    };
    if components.last().is_some_and(|c| c.0 == size) {
        return false;
    }
    if sides[0].len() == sides[1].len() {
        // A side swap would pair every row with a distinct *absent* column.
        fn augment(
            b: &Board,
            r: usize,
            cols: &[usize],
            used: &mut [bool],
            owners: &mut [Option<usize>],
        ) -> bool {
            for &c in cols {
                if b.cells[r][c] || used[c] {
                    continue;
                }
                used[c] = true;
                if owners[c].is_none_or(|s| augment(b, s, cols, used, owners)) {
                    owners[c] = Some(r);
                    return true;
                }
            }
            false
        }
        let mut owners = vec![None; n];
        if sides[0]
            .iter()
            .all(|&r| augment(board, r, &sides[1], &mut vec![false; n], &mut owners))
        {
            return false;
        }
    }
    [Axis::Row, Axis::Column].into_iter().any(|axis| {
        let mut odd = vec![false; n + 1];
        for &i in &sides[axis.index()] {
            odd[board.degree(axis, i)] ^= true;
        }
        odd.contains(&true)
    })
}

// Permuting identical lines preserves the board and whether a line was used.
fn classes(b: &Board, axis: Axis) -> Vec<Vec<usize>> {
    let mut groups = BTreeMap::new();
    for i in 0..b.n() {
        let signature = (
            b.touched[axis.index()][i],
            (0..b.n()).map(|j| b.live(axis, i, j)).collect::<Vec<_>>(),
        );
        groups.entry(signature).or_insert_with(Vec::new).push(i);
    }
    groups.into_values().collect()
}
fn representative_moves(b: &Board, mut visit: impl FnMut(Move)) {
    fn choose(groups: &[Vec<usize>], i: usize, m: &mut Move, visit: &mut impl FnMut(Move)) {
        if i == groups.len() {
            if !m.take.is_empty() {
                visit(m.clone());
            }
            return;
        }
        let start = m.take.len();
        choose(groups, i + 1, m, visit);
        for &j in &groups[i] {
            m.take.push(j);
            choose(groups, i + 1, m, visit);
        }
        m.take.truncate(start);
    }
    for axis in [Axis::Row, Axis::Column] {
        let other = classes(b, axis.other());
        for same in classes(b, axis) {
            let line = same[0];
            let groups = other
                .iter()
                .filter(|g| b.live(axis, line, g[0]))
                .cloned()
                .collect::<Vec<_>>();
            choose(
                &groups,
                0,
                &mut Move {
                    axis,
                    line,
                    take: Vec::new(),
                },
                &mut visit,
            );
        }
    }
}
fn check(n: usize, k: usize, t: usize, e: usize) {
    assert!(e <= 1);
    let mut endpoints = 0usize;
    let mut variants = 0usize;
    fn visit(
        board: &Board,
        remaining: usize,
        e: usize,
        endpoints: &mut usize,
        variants: &mut usize,
    ) {
        representative_moves(board, |m| {
            let mut next = board.clone();
            next.play(&m);
            *endpoints += 1;
            assert!(rejects_pairing(&next));
            *variants += 1;
            if e == 1 {
                // Every single flip is considered, including adding a removed cell.
                for r in 0..next.n() {
                    for c in 0..next.n() {
                        next.cells[r][c] ^= true;
                        assert!(rejects_pairing(&next));
                        next.cells[r][c] ^= true;
                        *variants += 1;
                    }
                }
            }
            if remaining > 1 {
                let reply = next
                    .protect(m.axis, 2 * (remaining - 1) - 1, e)
                    .expect("no protected degree");
                next.play(&reply);
                visit(&next, remaining - 1, e, endpoints, variants);
            }
        });
    }
    visit(&opening(n, k), t, e, &mut endpoints, &mut variants);
    println!(
        "{n}x{n}, opening {k}, {t} replies, edit radius {e}: {endpoints} representative endpoints, {variants} graph checks."
    );
}

fn demo(n: usize, k: usize, t: usize, e: usize) {
    assert!(n % 2 == 1 && k > 0 && k <= n && n >= size_bound(t, e) && n - k >= 2 * t + e);
    let mut board = opening(n, k);
    for j in 1..=t {
        let axis = if j % 3 == 1 { Axis::Column } else { Axis::Row };
        let line = (0..n)
            .find(|&i| !board.touched[axis.index()][i] && board.degree(axis, i) > 0)
            .unwrap();
        let live: Vec<_> = (0..n).filter(|&i| board.live(axis, line, i)).collect();
        let take = if j % 3 == 1 {
            live
        } else {
            live.into_iter().step_by(2).collect()
        };
        let action = Move { axis, line, take };
        board.play(&action);
        println!(
            "Reply {j}: Second takes {} from {:?} {}.",
            action.take.len(),
            axis,
            line + 1
        );
        if j < t {
            let m = board.protect(axis, 2 * (t - j) - 1, e).unwrap();
            board.play(&m);
            println!(
                "         First leaves {} in fresh {:?} {}.",
                board.degree(axis, m.line),
                axis,
                m.line + 1
            );
        }
    }
}

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    let num = |i: usize| {
        args[i]
            .parse::<usize>()
            .expect("expected a nonnegative integer")
    };
    match args.first().map(String::as_str) {
        Some("check") if args.len() == 1 => {
            check(7, 1, 1, 1);
            check(11, 1, 2, 0);
            check(13, 8, 2, 0);
        }
        Some("demo") if args.len() == 5 => demo(num(1), num(2), num(3), num(4)),
        _ => panic!("use check or demo N OPENING_SIZE REPLIES EDITS"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn graph_obstruction_never_rejects_a_paired_three_by_three() {
        let lines = nim21_square::lines(3, 3);
        for bits in 0u64..512 {
            let mut b = Board::new(3);
            for (r, row) in b.cells.iter_mut().enumerate().take(3) {
                for (c, cell) in row.iter_mut().enumerate().take(3) {
                    *cell = bits & (1 << (3 * r + c)) != 0;
                }
            }
            if nim21_square::pairing::has_pairing(bits, &lines) {
                assert!(!rejects_pairing(&b));
            }
        }
    }
    #[test]
    fn bound_covers_integer_choice_at_every_reset() {
        for t in 1..64 {
            for e in 0..16 {
                for j in 1..t {
                    for a in 0..=2 * j {
                        let b = 2 * j - a;
                        let q = 2 * (t - j) - 1 + e;
                        assert!(size_bound(t, e) >= 2 * b + 2 * q + 2 + a * (2 * q + 1));
                    }
                }
            }
        }
    }
}
