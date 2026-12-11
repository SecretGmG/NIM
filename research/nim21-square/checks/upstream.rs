// Compile against the pinned nim_light library. See RESEARCH.md.
use nim_light::{board::BitMatrix, evaluator::DfsSolver};
use nim21_square::labelled_nimbers;

fn main() {
    let solver = DfsSolver::default();
    let (rows, cols) = (3, 4);
    let values = labelled_nimbers(rows, cols);
    for (board, &expected) in values.iter().enumerate() {
        let mut matrix = BitMatrix::new(rows, cols);
        for r in 0..rows {
            for c in 0..cols {
                matrix.set(r, c, board & (1 << (r * cols + c)) != 0);
            }
        }
        assert_eq!(
            solver.nimber(&matrix),
            usize::from(expected),
            "board {board:#x}"
        );
    }
    println!(
        "All {} labelled 3x4 nimbers agree with nim_light.",
        values.len()
    );
}
