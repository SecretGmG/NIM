//! Labelled positions packed in row-major order, one bit per cell.
pub fn lines(rows: usize, cols: usize) -> Vec<u64> {
    assert!(rows > 0 && cols > 0 && rows <= 63 / cols);
    let mut masks = vec![0; rows + cols];
    for r in 0..rows {
        for c in 0..cols {
            let bit = 1 << (r * cols + c);
            masks[r] |= bit;
            masks[rows + c] |= bit;
        }
    }
    masks
}

/// Every nonempty subset of a single line. Singletons can occur twice.
pub fn moves(board: u64, masks: &[u64]) -> impl Iterator<Item = u64> + '_ {
    masks.iter().flat_map(move |line| {
        let live = board & line;
        std::iter::successors(Some(live), move |&s| s.checked_sub(1).map(|p| p & live))
            .take_while(|&s| s != 0)
    })
}

/// Exact mex at every labelled position. No symmetry or component reductions.
pub fn labelled_nimbers(rows: usize, cols: usize) -> Vec<u8> {
    let masks = lines(rows, cols);
    labelled_nimbers_for_lines(&masks)
}

/// Exact subset table for a shape with cells labelled by consecutive bits.
/// Missing cells never reappear, so the table needs no entries for them.
pub fn labelled_nimbers_for_lines(masks: &[u64]) -> Vec<u8> {
    let cells = masks.iter().fold(0, |all, mask| all | mask);
    assert!(cells < 1 << 25 && cells & (cells + 1) == 0);
    let mut values = vec![0; cells as usize + 1];
    for board in 1..values.len() {
        let mut seen = 0u64;
        for removed in moves(board as u64, masks) {
            seen |= 1 << values[board ^ removed as usize];
        }
        values[board] = seen.trailing_ones() as u8;
    }
    values
}

/// For a representative opening in row 0, group replies by line and counts.
pub fn report_openings(rows: usize, cols: usize, mut value: impl FnMut(u64) -> usize) {
    use std::collections::BTreeSet;
    let masks = lines(rows, cols);
    let full = (1 << (rows * cols)) - 1;
    println!("{rows}x{cols} full {}", value(full));
    for k in 1..=cols {
        let holes = (1 << k) - 1;
        let board = full ^ holes;
        let mut replies = BTreeSet::new();
        for (line, mask) in masks.iter().enumerate() {
            for removed in moves(board, std::slice::from_ref(mask)) {
                if value(board ^ removed) != 0 {
                    continue;
                }
                let description = if line == 0 {
                    format!("same-row({})", removed.count_ones())
                } else if line < rows {
                    let shifted = removed >> (line * cols);
                    format!(
                        "other-row({},{})",
                        (shifted & holes).count_ones(),
                        (shifted & !holes).count_ones()
                    )
                } else {
                    let includes_top = (removed & masks[0]).count_ones();
                    let label = if line - rows < k {
                        "hit-col"
                    } else {
                        "intact-col"
                    };
                    format!(
                        "{label}({includes_top},{})",
                        removed.count_ones() - includes_top
                    )
                };
                replies.insert(description);
            }
        }
        println!(
            "k={k} g={} replies={}",
            value(board),
            replies.into_iter().collect::<Vec<_>>().join(" ")
        );
    }
}

pub mod byte_board;
pub mod multisets;
pub mod pairing;
pub mod scores;
