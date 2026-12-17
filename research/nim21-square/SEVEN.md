# What the solver says about 7×7

The 7×7 square is a second-player win. These programs use the workspace solver to ask *how* the second player wins. The answer is that the strategy is rigid, and none of the five 5×5 parity rules explains it.

## Every winning reply

Open by taking k cells from the first row. The table counts labelled winning replies among all legal replies. The last column counts them up to row and column permutation and transposition.

| k | Winning replies | Legal replies | Up to symmetry | Reply types |
|---:|---:|---:|---:|---|
| 1 | 240 | 1602 | 1 | four cells of one line, one of them in the hole's row or column |
| 2 | 127 | 1507 | 3 | two cells of a column through a survivor; three below a hole; one below a hole plus five elsewhere in another row |
| 3 | 24 | 1428 | 1 | a survivor plus one cell below it |
| 4 | 69 | 1357 | 2 | a survivor plus four below it; one cell below a hole |
| 5 | 87 | 1290 | 2 | a survivor plus five below it; four cells below a hole |
| 6 | 73 | 1225 | 3 | clear the survivor's column, leaving a full 6×6; five cells below a hole; one below a hole plus one elsewhere in another row |
| 7 | 7 | 1161 | 1 | clear a column |

Every labelled reply of a winning type wins. The counts agree with the [historical opening profiles](results/historical-7.txt). After a one-cell or three-cell opening the second player has no real choice. [Full output](results/replies-7.txt)

## The 5×5 parity rules do not lift

[PATTERNS.md](PATTERNS.md) found exactly five square-symmetric parity scores built from shapes of at most six cells that a winning 5×5 strategy can keep at zero. Lift each to 7×7 by counting the same shapes. Scores 3, 4 and 5 give zero to some winning reply after every opening, and scores 1 and 2 already fail after the singleton.

The full check asks for more. On a losing board with score zero, every attack must have a winning reply that again has score zero and passes the same check. Positions are identified up to row and column permutation and transposition, which preserves every score. On 3×3 and 5×5 all five scores pass, reproducing the earlier result. **On 7×7 all five fail.** Some opening has no reply from which the score can be kept at zero to the end of the game. All five runs together take 13 minutes and 1.5 GB on a 12-thread laptop. [Output](results/sustain.txt)

A score that works on every odd square therefore needs shapes of more than six cells or shapes that first fit at side seven. The forced replies after the one-cell and three-cell openings are the natural training data for such a search.

The output also reports the shallowest attack that a tried continuation could not answer. On 5×5 these are dead ends inside a successful strategy. A failure at ply 1 means the score is not maintainable at all.

## A candidate lemma from full cores with arms

Take a full m×m core with m even. Add a row with a cells under core columns, a column with b cells beside core rows, and optionally the corner cell where the new row and column meet. With the corner and a=b=m this is the full odd square of side m+1. The losing pairs (a, b) are

| Core | Without corner | With corner |
|---|---|---|
| 2×2 | (0,0), (1,1) | (2,2) |
| 4×4 | (0,0), (3,3) | (2,2), (4,4) |
| 6×6 | (0,0), (1,1), (2,2), (3,5), (5,3) | (4,4), (6,6) |

The corner column suggests a statement that could support induction. **On an odd square of side at least five, removing two cells from one row and two from one column, avoiding their crossing, leaves a losing position.** It holds on 5×5 and 7×7. Without the corner the pattern is irregular. [Output](results/arms.txt)

This differs from [CROSS.md](CROSS.md), where the arms run into fresh columns and rows outside the core.

## Boards with all holes in two lines

Every winning reply in the table above leaves holes in at most two lines. So it is natural to look for a regular pattern in that family. A perpendicular board removes `a` cells of one row and `b` cells of one column, away from their crossing, and also the crossing when x = 1. A parallel board removes `p` columns from two rows together and `q` and `s` further cells from each row alone. The losing boards are

| Side | Perpendicular, x = 0 | Perpendicular, x = 1 | Parallel (p, q, s) |
|---|---|---|---|
| 3 | (0,0) | (1,1), (2,2) | (0,0,0), (1,0,1) |
| 5 | (0,0), (2,2) | (1,1), (4,4) | (0,0,0), (1,0,1), (3,0,2) |
| 7 | (0,0), (2,2) | (1,3), (4,4), (5,5), (6,6) | (0,0,0), (1,0,3), (1,1,5) |

The full square and the cross (n−1, n−1, 1) are losing at all three sizes. The candidate lemma (2, 2, 0) holds at 5 and 7 only. At 3 the crossing is isolated from a full 2×2 block, so taking it wins. [Output](results/twoline.txt)

## Commands

From this directory:

```sh
cargo run --release --bin replies -- 7
cargo run --release --bin sustain -- 7 first
cargo run --release --bin sustain -- 7 1 2 3 4 5
cargo run --release --bin arms -- 6
cargo run --release --bin twoline -- 7
```

`sustain` reads the five scores from [results/polynomial.txt](results/polynomial.txt). Its yes/no answers are reproducible. The counts of boards, attacks and scored positions depend on which branches the parallel search visits first, so they vary between runs. `arms` prints exact nimbers instead of outcomes when `EXACT=1` is set.

## Other rectangles

Odd squares are special among odd rectangles. Exact nimbers from the workspace solver are

| | 3 | 5 | 7 | 9 |
|---|---:|---:|---:|---:|
| **3** | 0 | 2 | 6 | 4 |
| **5** | 2 | 0 | 3 | 1 |

so the conjecture is about squares, not about odd sides. 5×9 takes under two minutes; 7×9 does not finish in four. From the repository root run `cargo run --release --example solve -- rect 5 9`.
