//! Exact P/N for bounded-height boards up to a given width, modulo column
//! permutations. A cached bit per row replaces enumeration of its subsets.
pub struct Multisets<const T: usize> {
    table: Vec<u8>,
    offset: [Vec<usize>; T],
    cap: usize,
    max_width: usize,
}
pub const P: u8 = 1;
impl<const T: usize> Multisets<T> {
    pub fn new(width: usize, cap: usize) -> Self {
        assert!(T.is_power_of_two() && (2..=32).contains(&T));
        let mut offset: [Vec<usize>; T] = std::array::from_fn(|_| vec![0; width + 2]);
        for j in (1..T).rev() {
            for v in 0..=width {
                let next = if j + 1 >= T / 2 { v.min(cap) } else { v };
                let suffixes = if j + 1 == T {
                    1
                } else {
                    offset[j + 1][next + 1]
                };
                offset[j][v + 1] = offset[j][v] + suffixes;
            }
        }
        let first_limit = if T == 2 { width.min(cap) } else { width };
        let total = offset[1][first_limit + 1];
        let mut s = Self {
            table: Vec::with_capacity(total),
            offset,
            cap,
            max_width: width,
        };
        s.enumerate(&mut [0; T], 1, width);
        assert_eq!(s.table.len(), total);
        s
    }
    fn enumerate(&mut self, q: &mut [usize; T], j: usize, limit: usize) {
        if j == T {
            let state = self.evaluate(q);
            self.table.push(state);
            return;
        }
        let limit = if j == T / 2 {
            limit.min(self.cap)
        } else {
            limit
        };
        for v in 0..=limit {
            q[j] = v;
            self.enumerate(q, j + 1, v);
        }
    }
    fn rank(&self, q: &[usize; T]) -> usize {
        (1..T).map(|j| self.offset[j][q[j]]).sum()
    }
    fn evaluate(&self, q: &[usize; T]) -> u8 {
        let rank = self.table.len();
        let mut prefix = [0; T];
        let mut occupied = 0u32;
        for t in 1..T {
            if q[t] > 0 {
                prefix[t] = prefix[t - 1] + self.offset[t][q[t]] - self.offset[t][q[t] - 1];
            } else {
                prefix[t] = prefix[t - 1];
            }
            if q[t] > q.get(t + 1).copied().unwrap_or(0) {
                occupied |= 1 << t;
            }
        }
        let mut row_moves = 0;
        let mut col_wins = false;
        while occupied != 0 {
            let t = occupied.trailing_zeros() as usize;
            occupied &= occupied - 1;
            let child = |s: usize| self.table[rank - (prefix[t] - prefix[s])];
            for r in 0..T.trailing_zeros() {
                let bit = 1 << r;
                if t & bit != 0 && child(t ^ bit) & (P | ((bit << 1) as u8)) != 0 {
                    row_moves |= (bit << 1) as u8;
                }
            }
            if !col_wins && row_moves == 0 {
                let mut s = t;
                while s > 0 {
                    s = (s - 1) & t;
                    if child(s) & P != 0 {
                        col_wins = true;
                        break;
                    }
                }
            }
        }
        if row_moves == 0 && !col_wins {
            P
        } else {
            row_moves
        }
    }
    pub fn len(&self) -> usize {
        self.table.len()
    }
    pub fn is_empty(&self) -> bool {
        self.table.is_empty()
    }
    pub fn state(&self, columns: &[usize; T]) -> u8 {
        let mut q = [0; T];
        for t in (1..T).rev() {
            q[t] = columns[t] + q.get(t + 1).copied().unwrap_or(0);
        }
        assert!(q[1] <= self.max_width && q[T / 2] <= self.cap);
        self.table[self.rank(&q)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_row_respects_its_cap() {
        let positions = Multisets::<2>::new(5, 2);
        assert_eq!(positions.len(), 3);
        assert_eq!(positions.state(&[0, 0]), P);
        assert_eq!(positions.state(&[0, 2]), 2);
    }
}
