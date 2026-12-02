// Check the actual lettered table printed for the reader against labelled moves.
use nim21_square::{lines, moves};
fn cells(labels: &str) -> u64 {
    let squares = [2, 4, 5, 6, 7, 8];
    labels
        .bytes()
        .fold(0, |mask, l| mask | 1 << squares[(l - b'a') as usize])
}
#[test]
fn printed_three_by_three_strategy() {
    use std::collections::BTreeSet;
    let board = cells("abcdef");
    let masks = lines(3, 3);
    let mut covered = BTreeSet::new();
    for line in include_str!("../THREE.md")
        .lines()
        .filter(|s| s.starts_with("| ") && s.as_bytes()[2].is_ascii_lowercase())
    {
        let fields: Vec<_> = line.trim_matches('|').split('|').map(str::trim).collect();
        let attack = cells(fields[0]);
        let reply = cells(fields[1]);
        covered.insert(attack);
        assert!(moves(board, &masks[..3]).any(|m| m == attack));
        assert!(moves(board ^ attack, &masks).any(|m| m == reply));
        let remaining = board ^ attack ^ reply;
        let pairs: Vec<_> = fields[2]
            .split(", ")
            .map(|s| {
                let (a, b) = s.split_once('–').unwrap();
                (cells(a), cells(b))
            })
            .collect();
        let listed = pairs.iter().fold(0, |s, (a, b)| s | a | b);
        assert_eq!(remaining, listed);
        assert_eq!(remaining.count_ones() as usize, 2 * pairs.len());
        for taken in moves(remaining, &masks) {
            let mut mirrored = 0;
            for &(a, b) in &pairs {
                if taken & a != 0 {
                    mirrored |= b;
                }
                if taken & b != 0 {
                    mirrored |= a;
                }
            }
            assert!(moves(remaining ^ taken, &masks).any(|m| m == mirrored));
        }
    }
    assert_eq!(covered, moves(board, &masks[..3]).collect());
}
