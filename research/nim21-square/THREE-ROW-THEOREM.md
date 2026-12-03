# The winning opening on every three-row rectangle

**Theorem.** On a full 3×n board of odd width n≥5, remove n−3 cells from one row. This is the unique winning type of opening, up to relabelling. On 3×3 the second player wins. On every other full three-row rectangle the first player wins.

For example, on **3×101** take 98 cells from one row. Leave the other two rows untouched. The resulting board has 205 cells, so its losing status cannot be explained by assigning a distinct partner to every cell. Which three columns survive makes no difference.

The engine of the proof is a more general theorem about **two full rows and a third row with exactly three cells**. For every width n≥3 this position is losing exactly when n is odd. Here is the shape on 3×9.

```text
A    ● ● ● ● ● ● ● ● ●
B    ● ● ● ● ● ● ● ● ●
C    ● ● ● · · · · · ·
```

This is a **computer-assisted proof for unbounded width**. The finite calculation checks a recurrence on representatives. The argument below proves that every larger board satisfies the same recurrence. A second verifier checks both directions of the losing-position criterion by enumerating whole moves.

**Any length of the short row.** If A and B are full and C has s cells, there is a complete rule even when s is large. For even width the position is P exactly at s=0. For odd width at least three it is P exactly at s=3. At width one every such position is N. To see uniqueness, a longer third row can be shortened to any smaller one in one move. The even-width anchor is the full 2×n board after C disappears.

## All winning openings on a full rectangle

| Width | Winning opening types |
|---|---|
| 1 | Clear the column. |
| 2 | Clear a row. |
| 3 | None. |
| 4 | Clear a row or clear a column. |
| Even n≥6 | Clear a row. |
| Odd n≥5 | Take n−3 from a row. |

**Odd widths.** The theorem about the displayed shape gives the winning row opening. Two different deletion sizes in the same row cannot both leave losing positions, since the less damaged board can move to the more damaged one. A singleton column move is also a one-cell row move. Removing two cells from a column leaves one survivor there. The next player clears that survivor's row to leave a full 2×(n−1), which is losing by a half-turn. Clearing a whole column leaves an even-width rectangle from which the next player can clear a row to leave that same even-by-even shape.

**Even widths.** Clearing a row leaves a full 2×n, so it is the only winning row size. Clearing a column leaves a full 3×(n−1), losing exactly for n=4 by the odd-width result and the 3×1 case. After two cells are taken from a column, play in its surviving cell's row. For n≥4 take that cell and leave exactly three of the other n−1 cells in its row. This hands over the losing shape of odd width n−1. For n=2 remove two cells from the other column so that the remaining two cells occupy different rows and columns. The 3×1 and 3×3 boundary cases also have direct hand proofs. [3×3 strategy](THREE.md)

## Play past the opening

After trimming C on 3×101, suppose the opponent removes one A cell from a column containing just A and B. You can reply in B. Take the lone B in the column they touched and one B from any of the three full columns. The certificate identifies the result as P.

For a different reply, count columns of types A, B, AB, C, AC, BC and ABC in that order. The following command gives the move just described. It also accepts larger widths and handles every position with at most three C cells.

```sh
cargo run --release --locked --offline --bin three_rows -- move 0 1 97 0 0 0 3
```

The move finder combines single-cell witnesses from the same certified row into one legal move, or returns a winning column deletion. Tests compare its moves with direct labelled play on 3×4.

## What the finite calculation tracks

From the displayed shape, row C can never grow. It suffices to classify all three-row positions with at most three live cells in C. Call the columns containing a C cell *marked*. Each marked column has one of four possible contents, C, AC, BC or ABC. Their four multiplicities sum to at most three. There are 35 such choices. Empty columns can be discarded.

Three unbounded counts describe all remaining columns. Let x count those containing only A, y those containing only B, and z those containing both A and B. Write h=min(x,y) and d=x−y. These counts and the marked multiplicities determine the board up to column permutations.

For each board we record four yes/no answers in one byte. Bit 0 means the position is losing (P). Bits 1, 2 and 3 record whether a move in A, B or C respectively can reach P. A winning column move needs no extra stored bit.

For a specified row, try deleting **one** live cell of that row in every possible column type. A winning move exists in that row exactly when at least one resulting board is P or already has a winning move in the same row. In the latter case, combine the two deletions. Conversely every nonempty row deletion starts with one of these single cells. For a column, try each nonempty subset directly. The current board is P exactly when none of its rows or columns can reach P. These equations, including the empty position, have a unique solution by induction on the number of cells.

## The candidate and the finite proof

The following rule specifies one candidate byte at **every** width. Its finite seed comes from the recurrence above on small boards. A wrong seed or a bad guess about a period would simply fail the checks.

1. If d>10, predict that only A has a winning row move and the board is N. For d<−10, predict the corresponding byte for B.
2. Otherwise keep the marked multiplicities and d. For h≥12 replace h by 12+((h−12) mod 8). For z≥16 replace z by 16+((z−16) mod 24). Leave smaller values as they are. Reconstruct x,y from the reduced h and the unchanged d. Read this finite representative's byte from the seed.

We verify the byte against the actual equations for all 35 marked multiplicities, all 0≤h≤20, all −12≤d≤12 and all 0≤z≤40. This is **753,375** cases.

**Why those checks cover every board.** In the row equations a step deletes one cell. In the column equations a step changes one column to a strict subtype or removes it. In either case h, d and z each change by at most one. For example, removing A from an AB column changes (x,y,z) to (x,y+1,z−1). Breaking a marked column can add at most one unmarked column. The available step types depend only on which counts are positive and the marked multiplicities.

- For h>20 shift both x and y down by a multiple of eight to give h in 13,…,20. All the same step types remain possible. The old and shifted successors still agree under the candidate rule because their smaller h is at least 12.
- For z>40 reduce z by multiples of 24 into 17,…,40. Its one-step neighbors remain in the periodic range starting at 16.
- For |d|>12 reduce the larger of x and y until |d|=12, keeping h fixed. All step types remain available, and every successor on either board still has the same sign of d and |d|>10. The candidate assigns the same constant byte in that region.

These reductions can be composed. Thus the candidate and the right hand side of every recurrence agree on the infinite domain. By uniqueness it is the true game value and the true row flags throughout this domain.

For the displayed position, x=y=0, there are three ABC columns, and z=n−3. The verifier checks that its P bit is set precisely for even z over the 40 seed values z=0,…,39. The tail period 24 is even, so the equivalence holds for every z≥0. This proves the theorem. [Checker](src/bin/three_rows.rs) · [Recorded output](results/three-row-proof.txt)

## Independent whole-move verification

A second calculation reads only the candidate P bits. It checks directly that a P board has no move to P and every N board has at least one. The two checks share the finite seed. The second derives neither legal moves nor outcomes from the first checker's row flags. Any candidate P set passing this check is correct.

For a move in A, let i be the number of A-only cells taken and j the number of AB columns hit. Choose any subset of A cells from marked columns as well. The new unmarked counts are (x−i,y+j,z−j), so the new difference is d−i−j. A move in B reverses the roles. A C move converts at most three marked columns to unmarked ones. A column move changes just one column. The code considers all these possibilities, with actual subsets of the labelled marked columns.

Here the finite check uses |d|≤14, h=0,…,43 and z=0,…,63. From that band any A or B move reaching candidate P must have i+j≤24 because its final |d|≤10. Reducing a large h by multiples of 8 into 36,…,43 preserves all these choices and the candidate values of their destinations, since 36−24=12. Reducing a large z by multiples of 24 into 40,…,63 works for the same reason, since 40−24=16. C and column moves have still smaller effects. For d=14 a winning move must use A, since even a full C move changes d by at most three. From any d>14 keep y and z fixed and include all extra A-only cells in that same winning row deletion. The negative tail follows by exchanging rows. This proves that the whole-move check also covers every width.

All **2,858,240** representative checks passed. The seed builder also agrees with direct labelled mex and row moves on every one of the 32,768 subsets of 3×5. [Whole-move verifier](src/bin/strip_audit.rs) · [Recorded output](results/three-row-audit.txt)

## Run the proof

```sh
cargo run --release --locked --offline --bin three_rows -- prove
cargo run --release --locked --offline --bin strip_audit
cargo test --release --locked --offline --bin three_rows
```

The first two commands verify infinite statements via the reductions above. For the separate discovery experiment, `cargo run --release --locked --offline --bin three_rows -- 225 three-live` tests the indicated bounded range. [Discovery output](results/three-row-discovery.txt)

## Why this does not yet settle the square conjecture

The proof relies on only two unbounded rows and at most three marked columns. A natural extension would say that on any wider odd rectangle the winner should leave the shorter dimension's number of cells in one row. On **5×9**, that would mean leaving five. In fact **leaving two** is winning. The two-row-lengths argument above makes leaving five losing as an opening, because the next player can cut it to two. A row-and-column search and a separate enumeration of 32,346,512 five-row column multisets found the same losing board with row lengths 9,9,9,9,2. This is a counterexample to that extension. On the full 5×9 board there is also a winning column opening, taking three cells and leaving two in that column. An exhaustive check of all 273,438,880 column multisets found exactly these two opening types. This rules out a possible route to the square conjecture. If winning openings on an odd-by-odd rectangle always belonged to just one axis, transposition would force equal-sided boards to be losing. Both axes win on 5×9. [All opening types](results/five-nine-search.txt) · [Independent exhaustive check](results/five-nine-all.txt) · [Five-row search](src/bin/five_rows.rs) · [Independent check](results/five-nine-raw.txt)

Ferry's 2002 discussion gives the winning two-cell opening on 3×5. A search under Nim21, Fraenkel's Two-Dimensional Nim and row/column taking games did not locate this all-width rule. That search does not establish historical priority. [Original discussion](https://groups.google.com/g/sci.math/c/-EHfgnl74_0)
