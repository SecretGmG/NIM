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

The odd-square conjecture itself is not proved here. `lose_square_iff` reduces it to openings of 1 to n−2 cells.

## Build

```sh
lake exe cache get   # download compiled Mathlib
lake build
```

The first command downloads about 7 GB. A full build of this project then takes under a minute.
