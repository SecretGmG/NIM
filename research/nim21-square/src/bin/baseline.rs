use nim21_square::{labelled_nimbers, report_openings};

fn main() {
    for (rows, cols) in [(1, 1), (2, 2), (3, 3), (3, 5), (4, 4), (5, 5)] {
        let values = labelled_nimbers(rows, cols);
        report_openings(rows, cols, |board| values[board as usize] as usize);
    }
}
