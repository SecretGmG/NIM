//! Losing positions of a 3x3 core with private cells in row A and column 1.
//! One step in a private heap may also take any surviving core cells on
//! its attachment line. The general bound and period proof are in CROSS.md.
use nim21_square::{lines, moves};

const SIDE: usize = 3;
const CELLS: usize = SIDE * SIDE;
const BASE: usize = 7;
const PERIOD: usize = 4;

struct Table {
    length: usize,
    p: Vec<Vec<bool>>,
}

impl Table {
    fn new(length: usize) -> Self {
        let masks = lines(SIDE, SIDE);
        let mut table = Self {
            length,
            p: Vec::new(),
        };
        for board in 0..1usize << CELLS {
            let mut blocked = vec![false; length * length];
            for (i, mask) in masks.iter().enumerate() {
                for take in moves(board as u64, std::slice::from_ref(mask)) {
                    let child = &table.p[board ^ take as usize];
                    for x in 0..length {
                        for y in 0..length {
                            let index = length * x + y;
                            if !child[index] {
                                continue;
                            }
                            match i {
                                0 => {
                                    for start in x..length {
                                        blocked[start * length + y] = true;
                                    }
                                }
                                SIDE => blocked[index..(x + 1) * length].fill(true),
                                _ => blocked[index] = true,
                            }
                        }
                    }
                }
            }
            let mut p = vec![false; length * length];
            let mut used = vec![false; length];
            for x in 0..length {
                // Earlier x-coordinates occupy columns via a pure x-heap move.
                // A pure y-heap move prohibits a second P in the same row.
                if let Some(y) = (0..length).find(|&y| !blocked[x * length + y] && !used[y]) {
                    p[x * length + y] = true;
                    used[y] = true;
                }
            }
            table.p.push(p);
        }
        table
    }
    fn at(&self, board: usize, x: usize, y: usize) -> bool {
        self.p[board][self.length * x + y]
    }
}
fn main() {
    // One layer contains all subboards and all offsets -9 through 9.
    // A repeated block of 18 layers determines the entire infinite tail.
    let check_end = BASE + 2 * CELLS + PERIOD;
    let table = Table::new(check_end + CELLS);
    for board in 0..1usize << CELLS {
        for h in BASE..BASE + 2 * CELLS {
            for d in -(CELLS as isize)..=CELLS as isize {
                let x = h + d.max(0) as usize;
                let y = h + (-d).max(0) as usize;
                assert_eq!(
                    table.at(board, x, y),
                    table.at(board, x + PERIOD, y + PERIOD)
                );
            }
        }
    }
    let full = (1usize << CELLS) - 1;
    for h in 0..BASE + PERIOD {
        for d in -(CELLS as isize)..=CELLS as isize {
            let x = h + d.max(0) as usize;
            let y = h + (-d).max(0) as usize;
            let expected = x == y && h != 1 && (h < 6 || h % 4 != 2);
            assert_eq!(expected, table.at(full, x, y));
        }
    }
    println!("All 512 subboards agree across 18 consecutive layers shifted by four.");
    println!("Full 3x3 core: P iff x=y, x!=1, and either x<6 or x mod 4 != 2.");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn added_arms_match_direct_labelled_game() {
        let table = Table::new(3);
        let g = nim21_square::labelled_nimbers(5, 5);
        for b in 0..512 {
            let core = (0..9).fold(0usize, |a, i| a | (((b >> i) & 1) << (5 * (i / 3) + i % 3)));
            for x in 0..=2 {
                for y in 0..=2 {
                    let first = ((1usize << x) - 1) << 3;
                    let second = (0..y).fold(0usize, |a, r| a | (1 << (5 * (3 + r))));
                    assert_eq!(table.at(b, x, y), g[core | first | second] == 0);
                }
            }
        }
    }
}
