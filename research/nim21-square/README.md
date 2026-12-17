# Nim21 on squares and three-row rectangles

On a full square grid, two players take turns removing any nonempty selection of cells from a single row or column. Gaps are allowed. Whoever takes the last cell wins. The conjecture says the second player can win on every square of side at least two.

**The odd-square conjecture remains open.** On both 5×5 and 7×7 the opener can force the same five-cell endgame against every winning defence. On 9×9 the position with that endgame inside a full two-row, two-column frame is winning for the opener. This rules out leaving the frame untouched until the opener plays there, even if the defender can change the inner strategy. [Forced plays and the obstruction to induction](FORCED.md)

**What would a 9×9 counterexample require?** If the first player wins by taking five, six or seven cells, their strategy must be able to leave at least ten inequivalent losing shapes after their second move. The argument also gives a new way to settle 7×7 by checking two winning positions. [Opening tests and the 9×9 bounds](ESCAPE.md)

**How does this scale?** On 101×101, a winning opening of 51 cells would require at least 48 different shapes after three moves. Any winning opening removing between 2 and n−1 cells must also handle holes requiring three lines to cover. [General bounds and Lean proof](THREE-LINES.md)

## Try this on 5×5

Take three cells in one row. The only winning reply clears a different row. Now take the two survivors in your opening row. Your opponent faces a full 3×5 and must take two cells from one row to keep the win. In two replies you have forced a position with row lengths **5, 5, 3**. It has thirteen cells and no pairing. [Worked endgame and playable strategy](PATTERNS.md)

- **Five nonlinear parity rules work on 5×5.** Assigning a fixed weight to every cell and restoring their sum cannot work there, even with arbitrary abelian-group weights. Counting small shapes does better. Six cells is the minimum degree of a nonconstant board-symmetric parity score that a winning strategy can maintain. [Additive obstruction](ADDITIVE.md) · [Sharp degree threshold](PATTERNS.md)
- **A mirror cannot take over after a bounded number of replies on odd squares.** After a singleton opening on 101×101 the opener can keep a pairing out of reach for six replies. The guaranteed delay grows without bound with the side length. The result allows exceptions on a prescribed number of cells. [Strategy and proof](DELAY.md)
- **How far away is a pairing?** On 101×101, opening with 51 cells puts the nearest paired board 150 individual cell edits away. There are exact formulas after every opening and after every second move on any odd square. [Distance formulas](PAIRING-EDITS.md)

## A winning move you can use

On a full **3×n** rectangle of odd width greater than three, **leave exactly three cells in one row**. On 3×5 take two. On 3×101 take 98. You leave two full rows and one short row, a losing position for your opponent. This is the only winning type of opening. The 3×3 square itself is a second-player win.

Every position after that opening has at most three cells left in the short row. Two independent recurrence checks classify this whole family at arbitrary width. The proof explains why checking finitely many cases suffices. At height five the analogous rule already fails on 5×9. The winner can leave **two** cells in a row or **two** in a column. [All-width theorem, proof and commands](THREE-ROW-THEOREM.md)

## What the odd-square pairing theorem says

Imagine drawing a partner on the board for every cell. Whenever your opponent takes several cells, you take their partners. For this to work, the partners must still be present and must all lie in one line. On an even-by-even board you can pair each cell with the one opposite it under a half-turn. You always get the last move.

**On every odd square of side at least five, the second player can force such a pairing within their first two replies exactly when the opening empties a line or leaves just one cell in it.** The second player can choose the pairing after seeing the moves. It can be any pairing of cells, including one that looks nothing like a rotation.

For example, on 9×9, if the first player removes eight cells from a row, clear the column through the surviving cell. That leaves a full 8×8 square. If they take all nine, clear any column. But if they take one through seven cells, they can foil every attempt to settle into a fixed pairing by the second reply. A strategy for those openings has to handle more of the game. [Proof with all cases](PROOF.md)

## What happens on 5×5

Here is a way to measure the difficulty of an opening. The second player tries to reach a position with a fixed pairing as quickly as they can guarantee. The first player tries to delay that moment. Count the second player's replies, including the one that establishes the pairing. The empty board counts as paired.

| Cells removed in the opening | 1 | 2 | 3 | 4 | 5 |
|---|---:|---:|---:|---:|---:|
| Replies required in the worst case | **9** | **8** | **7** | **1** | **1** |

The 5×5 square is a second-player win in every column of the table. After a one-cell opening, nine replies suffice against any play, and the first player can prevent an earlier guarantee. Two Rust calculations obtained the same numbers, one of them evaluating all 33,554,432 labelled boards. These are exact finite computations. [Definitions, commands and results](RESEARCH.md)

On **3×3**, at most two replies suffice. On **7×7**, a fresh search independently confirmed that all seven opening sizes leave a winning reply. Each opening has only one to three winning replies up to row and column permutation. None of the five 5×5 parity rules can be maintained throughout 7×7. [Reply counts, failed lifts and a candidate lemma](SEVEN.md)

## Machine-checked proofs

A Lean project proves the pairing principle, every even square, 3×3 and 5×5. It also proves that a single two-line pattern of holes can answer at most four opening sizes. Two particular patterns would suffice to settle 9×9 if both are losing. Their outcomes are unknown. [Opening sizes and reply patterns](COVER.md) · [Lean proofs](lean/README.md)

## Where to start

- [See a periodic family on odd square supports](CROSS.md). Adding equally long arms to a 3×3 core can produce either outcome, even though every board in the family is connected and has an odd number of cells.
- [Play the 3×3 proof by hand](THREE.md). It fits on one board and a small response table.
- [Read the odd-square theorem](PROOF.md). The proof uses empty rows, empty columns and the untouched rectangle in the middle.
- [See exactly when two damaged rows make a losing position](TWO-ROWS.md). This gives a positive strategy for an infinite family, including every two-row board.
- [Compare a forced strategy with the shortest possible route to a pairing](PAIRING-DISTANCE.md). If both players cooperate and every line must stay live, the minimum is six moves on large odd squares for some openings and seven for the rest.
- [Save and resume the 7×9 search](EDGE.md). The [RAM and disk experiments](EDGE-MEMORY.md) compare recomputation with disk spill under hard memory limits.
- [Reproduce the computations and inspect the failed strategies](RESEARCH.md).

The programs use stable Rust and the crates pinned in the workspace lockfile. Several of them, including the 7×7 programs in [SEVEN.md](SEVEN.md), use the workspace solver `taking_game`. From this directory, run `cargo run --release --bin distance` for the 3×3 and 5×5 tables.
