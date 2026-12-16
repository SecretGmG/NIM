# Five cells that rule out a 7×7 to 9×9 induction

Pick **any** two rows and two columns of a full 9×9. Call their union the frame and the remaining 7×7 the interior. Suppose the second player wants to leave the frame alone while the first player plays inside and there are still interior cells to take.

**No winning strategy can do this.** This applies even if the defender is free to choose any interior replies, change plans after each attack and play without restrictions once the opener touches the frame. The same result holds for 5×5 inside 7×7.

The 9×9 outcome remains open. The result also applies starting at the proposed [T(1,3) reply on 9×9](COVER.md), provided the frame avoids its five holes. If that reply wins, its continuation has to be able to break into the frame first.

## The forced position

Write P for a position that loses for the player to move and N for one that wins. A winning defender must hand back a P position after every attack. On both 5×5 and 7×7 the opener can force the defender to hand back exactly this shape, up to reordering rows and columns and transposing. All unshown cells are empty.

```text
##.
#..
.#.
..#
```

Here are the two plays. Number lines from 1. R5(1–3) means take columns 1 through 3 in row 5. C5(1,5) means take rows 1 and 5 in column 5. The rightmost column counts winning replies among all distinct legal replies, with singletons counted once.

| Interior | Attack | One winning reply | Cells left | Winning / legal |
|---|---|---|---:|---:|
| 5×5 | R5(1–3) | R4(1–5) | 17 | 4 / 212 |
| | R3(1–5) | C5(1,5) | 10 | 4 / 76 |
| | C4(1,2) | R2(5) | 7 | 1 / 26 |
| | R2(1) | R1(2) | 5 | 2 / 13 |
| 7×7 | R7(6) | C7(4–7) | 44 | 240 / 1602 |
| | C6(1–6) | C5(1–6) | 32 | 20 / 917 |
| | C4(1–7) | C3(1,2,4–7) | 19 | 9 / 445 |
| | C2(1–3) | C1(1,3–7) | 10 | 2 / 164 |
| | R1(7) | C2(4–7) | 5 | 1 / 24 |

**Every winning reply in each row leaves the same shape.** If the defender plays a different winning reply, relabel the remaining board to match the example before continuing. Only the live cells matter. The first reply on 7×7 gives T(1,3), so the last four rounds apply from that position directly.

For example, the last attack on 7×7 leaves nine cells. Of 24 possible replies, the only winning one takes the four remaining cells in column 2. The five survivors are (2,1), (2,7), (3,3), (3,7) and (7,5).

## Why the frame must be touched

There are just two larger-board evaluations per size. Both leave the moves completely unrestricted.

1. The **bare frame** is P. It contains 24 cells on 7×7 and 32 on 9×9.
2. Add the five cells inside. Orient them as in the diagram, transposing the entire square if necessary. **Take one frame cell in the row with two interior cells**, in either of the two new columns. The remaining 28 cells on 7×7 or 36 on 9×9 form a P position. So the frame plus the five cells is N.

The first fact forces a defender who respects the frame to play a winning interior strategy. If the attacker ever clears the last interior cells, the defender faces the bare frame and loses. Otherwise, the defender must answer inside. Thus against interior play the defender must always be the one to take the last interior cell. Equivalently, induction on the number of interior cells shows that every interior handover must be P.

Now follow the table. If the defender keeps the frame intact, the five-cell handover is forced. The second fact gives the opener an immediate winning move on the enlarged board. This contradiction rules out the proposed strategy. The opener only needs the five rounds against replies that win the interior game. A defender who hands back an N interior can instead be challenged by playing out an interior win.

More generally, when the interior and the bare frame are both P, a strategy respecting the frame exists **if and only if** the attacker cannot force a handover that becomes N on adding the frame. For the reverse direction, at a safe handover every attack has a P reply that is still safe, or that attack would force an unsafe handover. If the opener touches the frame, the enlarged position was P and the defender can switch to ordinary winning play. Lean proves this for arbitrary disjoint finite boards in [keepsFrame_iff](lean/NimSquare/Force.lean).

## How late can pairing be delayed?

Consider the interior game on its own. **Against every winning defence, the opener can keep a fixed pairing impossible until just two cells remain.** No earlier handover in either line can have a pairing. Otherwise the defender could start copying there, hand back only even cell counts and avoid the forced five. At five, remove the two cells in the first row of the diagram. The three remaining cells share no lines. Any reply leaves two isolated cells, which pair.

The diagram is also the unique five-cell P shape on a board of any dimensions. Here is a short check.

- If a line has all five cells, take them. If it has four, leave one of them noncollinear with the fifth cell and take the other three. With three cells in a longest line, orient it as a row. Take that row if the other two are noncollinear. Otherwise they lie on another line. If the two lines share a live cell, remove it to leave two independent pairs of collinear cells. If the lines are parallel and share one occupied column, remove the cell of the triple in that column. If they share two, remove the extra cell to leave a 2×2. With no shared coordinates, shorten the triple to a pair. All these remainders are P.
- Otherwise join cells sharing a line. Every component is a path or an even cycle. A move takes one vertex or two adjacent vertices. The nimbers of paths on one through five vertices are 1, 2, 3, 1, 4 respectively, by taking the mex over the possible splits. A four-cycle is P. Among partitions of five into these components, only a four-vertex path plus an isolated vertex has XOR zero.

The same argument below five cells gives only the empty board, two or four isolated cells, two independent pairs and a four-cycle as P positions. Each admits a fixed pairing. The diagram is therefore the smallest possible unpaired P position.

## Verification

The [Rust checker](src/bin/forced.rs) enumerates every labelled reply, checks nimber zero with the workspace solver, and tests isomorphism by trying all row orders and sorting columns in both orientations. The separate [frame checker](src/bin/frame.rs) verifies the bare frame and the explicit move above. A small direct search checks the classification on all subsets of at most five cells in 5×5, enough since five cells use at most five rows and columns. [Recorded reply counts](results/forced.txt)

Lean verifies the general criterion and the [5×5 forced shape](lean/NimSquare/ForceFive.lean) independently of the Rust solver. The 7×7 line and the framed positions are exact finite Rust results.

From this directory, run the following commands. The two slow tests are opt-in.

```sh
RAYON_NUM_THREADS=5 cargo run --release --locked --offline --bin forced
RAYON_NUM_THREADS=5 cargo test --release --locked --offline --bin forced --bin frame -- --include-ignored --test-threads=1
(cd lean && lake build)
```
