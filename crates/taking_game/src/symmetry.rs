//! Mirror strategies: a cheap certificate that a part has nimber zero.
//!
//! Suppose an involution `σ` of the nodes maps lines onto lines and moves
//! every node off all lines through it (`σ(L) ∩ L = ∅`). Whenever the first
//! player takes `S ⊆ L`, the second player can answer with `σ(S) ⊆ σ(L)`,
//! which is still present and disjoint from `S`, restoring a `σ`-symmetric
//! position. The second player therefore makes the last move: nimber zero.

use crate::{canon::Shape, label::stable_colours, nodes_iter};

/// Backtracking steps before giving up (the answer is then "not proven").
const BUDGET: usize = 4096;
const UNMAPPED: u8 = u8::MAX;

/// Whether `shape` has a mirror strategy.
///
/// Twins lie on the same lines, so σ never maps a node to its twin; it maps
/// whole twin classes onto equally large classes. The search therefore runs
/// on classes, as the nodes of a hypergraph whose lines are sets of classes.
pub(crate) fn has_mirror(shape: &Shape) -> bool {
    let k = shape.classes.len();
    if shape.lines % 2 == 1 || k % 2 == 1 {
        return false;
    }
    // σ preserves colours (which include class sizes) and pairs up distinct
    // lines and classes, so every colour class must have even size.
    let (line_colours, class_colours, lines) = stable_colours(shape.lines, &shape.classes);
    if !classes_are_even(&line_colours) || !classes_are_even(&class_colours) {
        return false;
    }
    let lines = &lines;
    let mut neighbours = vec![0u128; k];
    let mut lines_through = vec![Vec::new(); k];
    for (i, &line) in lines.iter().enumerate() {
        for class in nodes_iter(line) {
            neighbours[class] |= line;
            lines_through[class].push(i);
        }
    }
    let mut sorted = lines.clone();
    sorted.sort_unstable();

    let mut search = Search {
        lines,
        sorted,
        colors: class_colours,
        neighbours,
        lines_through,
        map: vec![UNMAPPED; k],
        budget: BUDGET,
    };
    search.extend()
}

fn classes_are_even(colors: &[u64]) -> bool {
    let mut colors = colors.to_vec();
    colors.sort_unstable();
    colors
        .chunk_by(|a, b| a == b)
        .all(|class| class.len() % 2 == 0)
}

struct Search<'a> {
    lines: &'a [u128],
    sorted: Vec<u128>,
    colors: Vec<u64>,
    neighbours: Vec<u128>,
    lines_through: Vec<Vec<usize>>,
    map: Vec<u8>,
    budget: usize,
}

impl Search<'_> {
    fn extend(&mut self) -> bool {
        let Some(node) = self.map.iter().position(|&m| m == UNMAPPED) else {
            return true;
        };
        for partner in node + 1..self.map.len() {
            if self.map[partner] != UNMAPPED
                || self.colors[partner] != self.colors[node]
                || self.neighbours[node] >> partner & 1 == 1
            {
                continue;
            }
            if self.budget == 0 {
                return false;
            }
            self.budget -= 1;
            self.map[node] = partner as u8;
            self.map[partner] = node as u8;
            if self.consistent(node) && self.consistent(partner) && self.extend() {
                return true;
            }
            self.map[node] = UNMAPPED;
            self.map[partner] = UNMAPPED;
        }
        false
    }

    /// Checks the lines through a freshly mapped node: mapped neighbours must
    /// map to neighbours of the image, and completely mapped lines to lines.
    fn consistent(&self, node: usize) -> bool {
        let image = self.map[node] as usize;
        let mapped_neighbours = nodes_iter(self.neighbours[node])
            .filter(|&other| self.map[other] != UNMAPPED)
            .all(|other| self.neighbours[image] >> self.map[other] & 1 == 1);
        mapped_neighbours
            && self.lines_through[node].iter().all(|&i| {
                let mut line_image = 0;
                for other in nodes_iter(self.lines[i]) {
                    match self.map[other] {
                        UNMAPPED => return true,
                        mapped => line_image |= 1 << mapped,
                    }
                }
                self.sorted.binary_search(&line_image).is_ok()
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Builder, Nodes};

    fn mirror(builder: Builder) -> bool {
        let parts = builder.build().parts();
        assert_eq!(parts.len(), 1);
        has_mirror(&parts[0].shape())
    }

    #[test]
    fn known_mirrors() {
        assert!(mirror(Builder::rect(2, 2)));
        assert!(mirror(Builder::rect(4, 8)));
        assert!(mirror(Builder::hyper_cube(3, 2)));
        assert!(mirror(Builder::hyper_cube(2, 4)));
        assert!(!mirror(Builder::rect(3, 3)));
        assert!(!mirror(Builder::hyper_cube(2, 7)));
        assert!(!mirror(Builder::hyper_tetrahedron(5)));
    }

    /// Nimbers of all subsets of `n <= 12` nodes, by brute force.
    fn brute_force(n: usize, lines: &[Nodes]) -> Vec<u8> {
        let mut nimbers = vec![0u8; 1 << n];
        for nodes in 1..1usize << n {
            let mut seen = 0u128;
            for &line in lines {
                let on_line = nodes & line as usize;
                let mut take = on_line;
                while take != 0 {
                    seen |= 1 << nimbers[nodes ^ take];
                    take = (take - 1) & on_line;
                }
            }
            nimbers[nodes] = seen.trailing_ones() as u8;
        }
        nimbers
    }

    #[test]
    fn mirrors_are_sound() {
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut random = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let mut found = 0;
        for _ in 0..4000 {
            let n = 2 * (2 + random() as usize % 5);
            // Random lines plus their images under a random fixed-point-free
            // involution, so that mirrors are common.
            let mut perm: Vec<usize> = (0..n).collect();
            for i in (1..n).rev() {
                perm.swap(i, random() as usize % (i + 1));
            }
            let mut sigma = vec![0; n];
            for pair in perm.chunks(2) {
                sigma[pair[0]] = pair[1];
                sigma[pair[1]] = pair[0];
            }
            let mut lines = Vec::new();
            for _ in 0..1 + random() % 4 {
                // At most one node of each pair, so σ moves the line off itself.
                let line = perm
                    .chunks(2)
                    .map(|pair| match random() % 3 {
                        0 => 1 << pair[0],
                        1 => 1 << pair[1],
                        _ => 0,
                    })
                    .fold(0, |line: Nodes, node| line | node);
                lines.push(line);
                if random() % 4 != 0 {
                    lines.push(nodes_iter(line).fold(0, |l, i| l | 1 << sigma[i]));
                }
            }
            let position = crate::Position::new(lines);
            for part in position.parts() {
                let lines = part.lines();
                if has_mirror(&part.shape()) {
                    found += 1;
                    let nimbers = brute_force(part.node_count() as usize, &lines);
                    assert_eq!(nimbers[nimbers.len() - 1], 0, "{part:?}");
                }
            }
        }
        assert!(found > 100, "only {found} mirrors found");
    }
}
