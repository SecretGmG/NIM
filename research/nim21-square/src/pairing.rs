//! Direct search for a pairing of cells. Adjacency means sharing a line.
//! A bijection preserving adjacency preserves every one-line subset: the
//! cells of any clique of size at least two are collinear on a rook board.
pub fn has_pairing(board: u64, lines: &[u64]) -> bool {
    if !board.count_ones().is_multiple_of(2) {
        return false;
    }
    let mut neighbor = [0; 64];
    let mut cells = board;
    while cells != 0 {
        let i = cells.trailing_zeros() as usize;
        cells &= cells - 1;
        let star = lines
            .iter()
            .filter(|&&l| l & (1 << i) != 0)
            .fold(0, |a, b| a | b);
        neighbor[i] = board & star & !(1 << i);
    }
    extend(board, &neighbor, &mut Vec::new())
}
fn extend(mut scan: u64, neighbor: &[u64; 64], pairs: &mut Vec<(usize, usize)>) -> bool {
    let free = scan;
    if free == 0 {
        return true;
    }
    let mut best = 0;
    let mut options = u64::MAX;
    while scan != 0 {
        let i = scan.trailing_zeros() as usize;
        scan &= scan - 1;
        let mut possible = free & !(neighbor[i] | 1 << i);
        let mut fits = 0u64;
        while possible != 0 {
            let j = possible.trailing_zeros() as usize;
            possible &= possible - 1;
            let a = neighbor[i];
            let b = neighbor[j];
            if a.count_ones() == b.count_ones()
                && pairs
                    .iter()
                    .all(|&(u, v)| ((a >> u) ^ (b >> v)) & 1 == 0 && ((a >> v) ^ (b >> u)) & 1 == 0)
            {
                fits |= 1 << j;
            }
        }
        if fits == 0 {
            return false;
        }
        if fits.count_ones() < options.count_ones() {
            best = i;
            options = fits;
        }
    }
    while options != 0 {
        let j = options.trailing_zeros() as usize;
        options &= options - 1;
        pairs.push((best, j));
        if extend(free ^ (1 << best) ^ (1 << j), neighbor, pairs) {
            return true;
        }
        pairs.pop();
    }
    false
}
