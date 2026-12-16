# Lean proofs

Machine-checked results about Nim21 (take any nonempty set of cells from one row or one column; whoever takes the last cell wins). `Lose S` says that the player to move from board `S` loses. Every theorem below depends only on Lean's standard axioms (`propext`, `Classical.choice`, `Quot.sound`). No `sorry` and no `native_decide`.

| Theorem | File | Statement |
|---|---|---|
| `lose_of_pairing` | [Basic](NimSquare/Basic.lean) | If an involution of the cells preserves the board and maps every move to a disjoint move, the second player wins. |
| `lose_rect_even` | [Basic](NimSquare/Basic.lean) | Every full even-by-even rectangle is a second-player win. |
| `lose_image_iff`, `lose_transpose` | [Odd](NimSquare/Odd.lean) | Relabelling by a line-preserving involution, for example transposing, keeps the outcome. |
| `lose_cross` | [Odd](NimSquare/Odd.lean) | An odd square minus one full row and one full column is a second-player win. |
| `not_lose_rect_even_odd` | [Odd](NimSquare/Odd.lean) | Every full even-by-odd rectangle with at least two rows is a first-player win. |
| `not_lose_square_long` | [Odd](NimSquare/Odd.lean) | On an odd square of side at least three, any opening that takes at least n−1 cells loses. |
| `lose_square_iff` | [Odd](NimSquare/Odd.lean) | An odd square of side at least three is a second-player win exactly when every opening of at most n−2 cells can be answered. |
| `loseB_iff` | [Small](NimSquare/Small.lean) | A direct game-tree search agrees with `Lose`, so kernel evaluation of it is a proof. |
| `lose_rect3` | [Small](NimSquare/Small.lean) | The 3×3 square is a second-player win. |
| `opening_equiv` | [Relabel](NimSquare/Relabel.lean) | On a full square the outcome after an opening depends only on how many cells it removes. |
| `wins_iff_largest_gap`, `lose_odd_iff_covered` | [Cover](NimSquare/Cover.lean) | If some opening sizes have no winning reply that leaves holes on two distinct lines, the largest such size is the unique winning opening size. |
| `Split.mem_candidates`, `cover_bound` | [Cover](NimSquare/Cover.lean) | Any one pattern of holes spanning two lines can answer at most four opening sizes. |
| `ArmPair.unique`, `Wins.gap` | [Arms](NimSquare/Arms.lean) | Each arm length has at most one losing partner. A winning opening of size k rules out partners for k and k−1. |
| `lose_rect9_of_two` | [Arms](NimSquare/Arms.lean) | **Conditional.** Two specific losing positions would suffice for 9×9. Both premises remain unproved. |
| `batch_sound` | [Certificate](NimSquare/Certificate.lean) | A reply table passing the checker proves every listed board losing. |
| `lose_rect5`, `lose_four_holes5` | [Five](NimSquare/Five.lean) | The full 5×5 and the 5×5 with two holes in a row and two in a column away from their crossing are both second-player wins. |
| `forces_iff`, `keepsFrame_iff` | [Force](NimSquare/Force.lean) | A forced goal meets every family closed under winning replies. When the interior and bare frame both lose, the defender can preserve the frame exactly when no unsafe handover is forced. |
| `Five.forces_endShape`, `Five.must_reach_five` | [ForceFive](NimSquare/ForceFive.lean) | Every winning 5×5 strategy admits a play reaching the same five-cell shape up to relabelling. |
| `Wins.third_line` | [Third](NimSquare/Third.lean) | If an opening of size 2 ≤ k < n wins, some losing position has holes requiring exactly three lines to cover. |
| `wins_iff_escapes`, `Wins.double` | [Escape](NimSquare/Escape.lean) | If k wins, every two-move position starting with k admits a winning move that destroys all such decompositions. |
| `lose_of_hook_tests`, `lose_rect9_of_hook_tests` | [Escape](NimSquare/Escape.lean) | A family of tests suffices for odd squares. All three 9×9 tests are open. |
| `Wins.profile_bound` | [Escape](NimSquare/Escape.lean) | A weighted count bounds how many distinct P profiles a winning opening requires. The [9×9 weights](../ESCAPE.md) are verified in Rust. |

The general odd-square conjecture remains open. [How the opening sizes fit together](../COVER.md)

## Checking the 5×5 strategy

The [Rust generator](../src/bin/certificate.rs) uses the workspace solver to choose replies. The [table](NimSquare/FiveData.lean) has 200 boards and 11,841 replies. Each board has up to 310 attacks, one for each nonempty subset of each line. This counts singletons once per axis.

Lean checks that the masks exhaust the legal moves, that each reply removes a legal nonempty subset of the remaining cells, and that the resulting board agrees with its target under the supplied relabelling. Every attack and reply strictly reduce the live cell count. Induction on that count validates the whole table even though entries can point forward. The proofs use kernel evaluation and require no assumption about the Rust solver.

Four additional layers list attacks on 1, 4, 12 and 6 labelled handovers. For every legal defence Lean checks that the next board occurs in the next layer or that a move into the proven book refutes the defence. The final 12 labelled boards are renamings of rows 3, 1, 2, 4. This proves the [forced endgame](../FORCED.md) on 5×5. The 7×7 line and the numerical frame evaluations are checked separately in Rust.

To regenerate and compare the data from this directory, run

```sh
cargo run --release --locked --offline --bin certificate > /tmp/nim21-five.lean
cmp /tmp/nim21-five.lean NimSquare/FiveData.lean
```

## Build

```sh
lake exe cache get   # download compiled Mathlib
lake build
```

The first command downloads about 7 GB. The 5×5 table takes about 30 seconds to check on the development laptop.
