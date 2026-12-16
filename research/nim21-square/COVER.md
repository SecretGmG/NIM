# How one losing position can answer four openings

Call a position **P** if the player to move loses. Consider a full n×n square. After two moves write H for the set of holes. A **proper reply** leaves holes that do not all fit on a single line. Say that H *covers* k when the remaining board is P and H can be split into two nonempty legal removals of which the first has size k. In this note we only count proper replies.

## The largest missing size wins

On the full square any two openings of the same size are equivalent. Transpose if needed to put each opening in a row, exchange those rows and pair the columns in the two set differences. This sends one opening to the other while preserving the game. Also, at most one opening size can win. From the smaller of two nested openings the next player can move to the larger, so the two resulting boards cannot both be P.

If k is uncovered, start by taking k cells. Either this already wins or the opponent can reach P. In the latter case all holes must fit on a single line, since a proper winning reply would cover k. The two moves can therefore be combined into one larger winning opening. Conversely a winning opening has no winning reply at all. Hence **if any sizes are uncovered, the largest uncovered size is the unique winning size.** This holds on every square.

On odd squares of side at least three we already have replies to n−1 and n. Consequently proving the conjecture is equivalent to covering 1 through n−2. A failed search for a particular kind of reply leaves open the possibility that a different pattern covers the same size. [Relabelling](lean/NimSquare/Relabel.lean) · [Largest gap criterion](lean/NimSquare/Cover.lean)

## Four is sharp

Suppose H has h holes, with d holes on its most damaged line. In any split into two moves, the larger move has size d or d−1. Indeed, each move contains at most d holes. At least one move has a hole outside the most damaged line, so contributes at most one hole on it. The other must supply at least d−1. Thus the only possible opening sizes are

```text
d, d−1, h−d, h−d+1.
```

Covering k different sizes requires at least ⌈k/4⌉ distinct patterns, even allowing arbitrary row and column permutations and transposition.

Write T(a,b) for the square missing the crossing of a row and column, a **further** cells in the row and b **further** cells in the column, with a,b positive. If T(a,b) is P, it covers a, a+1, b and b+1. Either player can remove the crossing and either axis can go first. For example, here is T(1,3) on 7×7, with holes shown as dots.

```text
..#####
.######
.######
.######
#######
#######
#######
```

Open with the single off-crossing hole in the first row and the reply takes four cells down the column. Open with both holes in the first row and the reply takes three. Reverse the moves to get the other two openings.

For fixed a there is at most one b for which T(a,b) is P. If two different lengths worked, the shorter could move to the longer in the same column. Transposing exchanges a and b. Hence losing pairs match lengths to partners, possibly themselves. **A winning opening k requires both k and k−1 to have no partner.** A partner for either would cover k. Length zero is excluded. [Formal statements](lean/NimSquare/Arms.lean)

## What this buys on 5×5, 7×7 and 9×9

- **5×5.** T(1,1) covers 1 and 2. The only winning reply to taking three cells clears a different row, so the perpendicular family alone is insufficient. The [Lean certificate](lean/README.md) proves the full square and the four-hole position with its crossing still live. That four-hole shape answers only the size-two opening.
- **7×7.** The [solver survey](results/twoline.txt) gives T(1,3) and T(5,5) as P. Together they cover all five short openings. Two patterns are optimal by the bound above. The survey is computational evidence independent of the Lean proof for 5×5.
- **9×9.** One sufficient pair would be T(1,3) and T(5,7), with 76 and 68 cells left. They cover 1–4 and 5–8, and clearing a full row has the usual reply to an 8×8. Lean proves this implication in `lose_rect9_of_two`. **Neither premise has been established.** If either fails, other pairs or more than two patterns could still work.

The outstanding problem is to prove that enough of these positions, or other proper reply patterns, really are P against arbitrary further play.

## Why adding two full rows and columns is delicate

**The 7×7 to 9×9 step fails.** A [forced five-cell position](FORCED.md) breaks the strategy on both 7×7 and 9×9. This applies even to the proposed T(1,3) on 9×9 with any full frame avoiding its holes. The earlier six-cell test below explains why checking just one endgame can miss the obstruction.

Try choosing a winning strategy on n×n and replaying it on the same cells inside (n+2)×(n+2) for as long as the opponent plays inside. Call the two extra full rows and two extra full columns the frame. Every position the inner strategy hands over has to stay P with the frame attached. Otherwise the opponent can switch to a winning move on the larger board at that point.

The following six live cells, up to row and column permutations and transposition, are unavoidable on 5×5 and 6×6. All unshown cells of the inner board are empty.

```text
##
##
.#
#.
```

On 5×5 the opponent can force this position against **any** winning strategy. On the corresponding 7×7 with the frame untouched it is N. Remove the two frame cells in the last displayed row to win. Consequently **no winning 5×5 strategy can simply be replayed inside 7×7** under this rule.

The same obstruction does not carry over automatically to the next size. On 7×7 a whole-row opening forces a full 6×6 in reply, by the [reply survey](SEVEN.md). Thus the same six-cell position is unavoidable on 7×7 too. This time its extension, with 38 live cells on 9×9, is P. That is one necessary test passed. The full 9×9 has 81 live cells and remains unresolved.

These frame results are exact finite Rust searches, separate from the Lean theorems. To reproduce the six-cell test from this directory, each argument is a row bit mask with the low bit on the left.

```sh
RAYON_NUM_THREADS=5 cargo run --release --locked --offline --bin frame -- 3 3 2 1
cargo test --release --locked --offline --bin frame
```

The [checker](src/bin/frame.rs) tracks whether the target can be forced. At a P board the opponent chooses the attack, so it suffices that the target is already present or that one attack forces it. At an N board the defender chooses among moves to P, so all such replies must force it. Induction on the cell count gives the result. The target comparison enumerates the orderings of the occupied rows and sorts columns in each orientation.

The larger-board search uses ordinary normal play with no restriction on moves. It keeps one representative of each choice among identical lines and stores complete bit matrices after sorting and transposition. Each transformation preserves the game. Tests compare it against direct mex on all 65,536 subsets of 4×4, check every one-cell transpose and verify the specific winning move above.
