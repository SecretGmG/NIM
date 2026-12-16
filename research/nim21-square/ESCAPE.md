# What a winning opening would force

If 9×9 is a first-player win, a winning strategy needs at least **four different losing shapes after its second move**. If the winning opening removes five, six or seven cells, it needs at least **ten**. The shapes must be available across different replies by the second player. The full outcome is still unknown.

The idea is to assume a winning opening and ask which moves the first player could possibly use next. It also gives a way to prove 7×7 using two test positions that are **both winning** for the player to move.

## A test for an opening of size k

Call a position P if the player to move loses, and N if the player to move wins. Say that the holes *split at k* when they can be made from the full square by a legal deletion of k cells and another nonempty legal deletion. The two deletions may be on the same line.

Suppose k wins. Every opening of that size wins by [relabelling](lean/NimSquare/Relabel.lean). So **every board whose holes split at k is N**. Its first deletion left P and the second move left N. In particular, a winning move from this board must destroy every possible split at k, even those using different lines. Call such a winning move an *escape*.

This gives an equivalence. **Size k wins if and only if every board whose holes split at k has an escape.** For the converse, if k loses, play a winning reply. This produces a P board with a split at k, where no winning move exists.

A simple test is to make two disjoint copies of an opening of size k. Any escape must go outside both original lines. A continuation on either line could be merged into the deletion on that line, leaving the other deletion of size k intact. The full test allows unequal deletions and checks all ways of regrouping the holes.

## Two tests settle 7×7

Write T(1,b) for the square missing a crossing, one more cell from its row and b more cells from its column. For example T(1,2) has these four holes.

```text
..#####
.######
.######
#######
#######
#######
#######
```

They split at 1, 2 and 3. Take the lone off-column hole first, or take the two holes below the crossing, or take the full three-hole column. The remaining holes always lie in a single line.

| Test | Sizes tested | Legal moves | Moves destroying at least one tested split | Winning moves among those |
|---|---|---:|---:|---:|
| T(1,2) | 1, 2, 3 | 1,333 | 1,329 | 0 |
| T(1,4) | 4, 5 | 1,195 | 1,144 | 0 |

On T(1,2) the only winning moves extend the damaged column by one hole, giving four choices. On T(1,4) they take three more cells from the damaged row, giving ten choices. All preserve every tested split. So none of 1 through 5 wins. The [even-square reply](lean/NimSquare/Odd.lean) handles 6 and 7. [Exact move counts and masks](results/probes.txt)

### Can the same argument work in general?

On odd n ≥ 5, try T(1,b) for each even b from 2 through n−3. Test b and b+1, and also 1 at b=2. If none admits an escape at its tested sizes, the square is P. The 9×9 version needs T(1,2), T(1,4) and T(1,6). **All three 9×9 tests are open.** This gives an alternative to [the two-pattern criterion](COVER.md). The test boards can have either outcome.

The rule **fails on 5×5**. From T(1,2), remove columns 2, 4 and 5 of row 4, numbering from 1. This leaves P and destroys the split at 3. A different test works there. Make three holes in row 1 and four in row 2, both starting at column 1. The only winning move removes the remaining cell in row 2, preserving the split at 3. T(1,1) handles sizes 1 and 2. A failed test alone says nothing about the winner.

## Counting the shapes a 9×9 counterexample would need

Fix the first deletion A of size k. Assign nonnegative integer weights to selected legal replies B. For each B, enumerate every legal third move C and discard it if the resulting holes still split at k. All the remaining moves are candidates, including ones that might lose. No 9×9 outcome is used.

Group each candidate by a profile of the holes A ∪ B ∪ C. For each row, count how many of its holes lie in columns with one hole, two holes, and so on. Do the same for columns. Sort the rows and columns separately, then sort the two lists. Relabelling and transposing preserve the profile. Merging inequivalent boards can only weaken this bound.

Charge a profile the weight of B once if any candidate for B has that profile. If k wins, **some** candidate for each B must actually leave P. Hence the profiles used by any winning strategy must jointly account for the total weight W. If no profile is charged more than M, at least ⌈W/M⌉ different profiles are needed.

| Opening k | W | M | Lower bound on distinct shapes |
|---:|---:|---:|---:|
| 1 | 7 | 2 | 4 |
| 2 | 71 | 10 | 8 |
| 3 | 81 | 10 | 9 |
| 4 | 49 | 6 | 9 |
| 5 | 64 | 7 | 10 |
| 6 | 55 | 6 | 10 |
| 7 | 55 | 6 | 10 |

These are lower bounds. Integer programming supplied the weights. The [checker](src/bin/probes/nine.rs) verifies the inequalities from scratch with integers, without an optimizer. Overlapping descriptions of a singleton reply simply add their weights. [Output](results/probes-nine.txt)

## Verification

[Lean](lean/NimSquare/Escape.lean) proves the equivalence, the double-opening obstruction, the conditional reduction and the general weighted bound. [Rust](src/bin/probes.rs) checks the finite moves and numerical bounds. To test a split, choose the second line. Every hole off it must fit in the first move, and the first line must contain at least k holes. These conditions suffice because holes on the intersection can fill out the first move, provided there are more than k holes in total. A test compares this rule with direct enumeration on all 65,536 subsets of 4×4.

Run from this directory. The first command only counts 9×9 candidates. The second solves positions through 7×7.

```sh
cargo run --release --locked --offline --bin probes -- --nine
RAYON_NUM_THREADS=4 cargo run --release --locked --offline --bin probes
cargo test --release --locked --offline --bin probes
(cd lean && lake build)
```
