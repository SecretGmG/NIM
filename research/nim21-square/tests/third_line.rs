//! Exhaust the labelled perpendicular tests in THREE-LINES.md through 5×5.
use std::collections::HashMap;

fn subsets(line: u32) -> impl Iterator<Item = u32> {
    std::iter::successors(Some(line), move |&s| s.checked_sub(1).map(|v| v & line))
        .take_while(|&s| s != 0)
}

#[test]
fn at_most_two_perpendicular_tests_per_position() {
    for n in 3..=5 {
        let rows: Vec<u32> = (0..n).map(|i| ((1 << n) - 1) << (i * n)).collect();
        let cols: Vec<u32> = (0..n)
            .map(|j| (0..n).map(|i| 1 << (i * n + j)).sum())
            .collect();
        let lines: Vec<_> = rows.iter().chain(&cols).copied().collect();
        let mut origins = HashMap::new();
        for &row in &rows {
            for &col in &cols {
                for a in subsets(row & !col).filter(|a| a.count_ones() >= 2) {
                    for b in subsets(col & !row).filter(|b| b.count_ones() == a.count_ones()) {
                        for &line in &lines {
                            for c in subsets(line & !(a | b)) {
                                if c & !row == 0 || c & !col == 0 {
                                    continue;
                                }
                                let h = a | b | c;
                                assert_eq!(h & row & col, 0);
                                let tests =
                                    origins.entry((h, a.count_ones())).or_insert_with(Vec::new);
                                if !tests.contains(&(a, b)) {
                                    tests.push((a, b));
                                    assert!(tests.len() <= 2);
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(!origins.is_empty());
        for &(h, _) in origins.keys() {
            for &u in &lines {
                assert!(lines.iter().all(|v| h & !(u | v) != 0));
            }
        }
    }
}
