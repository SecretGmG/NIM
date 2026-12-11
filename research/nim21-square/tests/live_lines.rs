// Validate the constructive upper bounds, including the cutoffs at n-3 and 6.
type Cell = (usize, usize);

fn construction(n: usize, k: usize) -> Vec<Vec<Cell>> {
    let mut turns = Vec::new();
    if n < 7 {
        turns.push((0..k).map(|c| (0, c)).collect());
        for r in 1..n {
            let mut line = vec![(r, r)];
            if r < k {
                line.push((r, 0));
            }
            turns.push(line);
        }
        return turns;
    }
    for r in 0..3 {
        let mut line: Vec<_> = (3..n).map(|c| (r, c)).collect();
        if r == 0 {
            if k < n - 3 {
                turns.push(line.drain(..k).collect());
            }
            if k >= n - 2 {
                line.push((0, 0));
            }
            if k == n - 1 {
                line.push((0, 1));
            }
        }
        turns.push(line);
    }
    for c in 0..3 {
        let mut line: Vec<_> = (3..n).map(|r| (r, c)).collect();
        if c > 0 || k < n - 2 {
            line.push((c, c));
        }
        if c == 0 && k == n - 1 {
            line.push((1, 0));
        }
        turns.push(line);
    }
    turns
}

#[test]
fn all_constructed_turns_and_mates_are_legal() {
    for n in [3, 5, 7, 9, 11, 21] {
        for k in 1..n {
            let turns = construction(n, k);
            assert_eq!(
                turns.len(),
                if n < 7 {
                    n
                } else if k < n - 3 {
                    7
                } else {
                    6
                }
            );
            assert_eq!(turns[0].len(), k);
            let mut live = vec![vec![true; n]; n];
            for line in turns {
                let (r, c) = line[0];
                assert!(line.iter().all(|p| p.0 == r) || line.iter().all(|p| p.1 == c));
                for (r, c) in line {
                    assert!(live[r][c]);
                    live[r][c] = false;
                }
            }
            let mate = |(r, c): Cell| {
                if n < 7 || (r < 3 && c < 3) {
                    (c, r)
                } else {
                    assert!(r >= 3 && c >= 3);
                    (n + 2 - r, n + 2 - c)
                }
            };
            for i in 0..n {
                assert!(live[i].iter().any(|&x| x));
                assert!(live.iter().any(|row| row[i]));
                for row_axis in [true, false] {
                    let line: Vec<_> = (0..n)
                        .map(|j| if row_axis { (i, j) } else { (j, i) })
                        .filter(|&(r, c)| live[r][c])
                        .collect();
                    let image: Vec<_> = line.iter().copied().map(mate).collect();
                    for (p, &q) in line.iter().zip(&image) {
                        assert_eq!(*p, mate(q));
                        assert!(live[q.0][q.1] && !line.contains(&q));
                    }
                    assert!(
                        image.iter().all(|p| p.0 == image[0].0)
                            || image.iter().all(|p| p.1 == image[0].1)
                    );
                }
            }
        }
    }
}
