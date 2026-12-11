//! Diagnostic: how many distinct canonical forms random relabellings of the
//! same position produce (1 is perfect).
use taking_game::{Builder, Nodes, Position, nodes_iter};

fn main() {
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut random = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let base = Builder::rect(5, 6).build();
    let (mut total, mut trials) = (0, 0);
    for _ in 0..200 {
        // A random subposition: drop some nodes.
        let drop: Nodes = (0..30)
            .filter(|_| random() % 4 == 0)
            .fold(0, |m, i| m | 1 << i);
        let position = base.play(drop);
        if position.parts().len() != 1 {
            continue;
        }
        let mut forms = std::collections::HashSet::new();
        for _ in 0..30 {
            let mut perm: Vec<usize> = (0..30).collect();
            for i in (1..30).rev() {
                perm.swap(i, random() as usize % (i + 1));
            }
            let mut lines: Vec<Nodes> = position
                .lines()
                .iter()
                .map(|&l| nodes_iter(l).fold(0, |m, i| m | 1 << perm[i]))
                .collect();
            for i in (1..lines.len()).rev() {
                lines.swap(i, random() as usize % (i + 1));
            }
            forms.insert(Position::new(lines).parts());
        }
        total += forms.len();
        trials += 1;
    }
    println!(
        "{:.2} forms per position over {trials} positions",
        total as f64 / trials as f64
    );
}
