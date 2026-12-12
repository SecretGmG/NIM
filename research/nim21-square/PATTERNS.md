# What a winning 5×5 strategy can preserve

**Six is the first pattern size that works.** Count copies of some chosen shapes of occupied cells, add the counts, and keep only the parity. Require the score to treat every row, every column and both board directions alike. On 5×5, no nonconstant score built from shapes of at most five cells can stay zero after every winning reply. Allow six-cell shapes and **exactly five** nonconstant scores can. A different winning strategy may be used for each score.

The finite theorem gives an actual reply finder. The following is one opening on which you can see the strategy without computing a score.

## A forced odd endgame in two replies

1. On 5×5, take three cells from one row. To keep the win, your opponent **must clear a different row**.
2. Take the two survivors of your opening row. The board is now a full 3×5. Your opponent's **only winning opening type** there is to take two cells from one row.

The result has row lengths **5, 5, 3** and thirteen live cells. Thus *every* winning 5×5 strategy can be forced to hand over this particular unpairable losing position. The second step enters the infinite three-row family whose strategy was proved separately. [5×5 winning replies](results/baseline.txt) · [Three-row theorem](THREE-ROW-THEOREM.md)

There are **95 unavoidable handover shapes** on 5×5, counting the initial and empty boards and identifying row permutations, column permutations and transposition. **31** have an odd number of cells after excluding the starting square. Unavoidable means the opener can force that particular shape if the responder keeps playing to win. Different targets may require different plays. [Complete list](results/polynomial.txt)

## What the score counts

A shape occurrence is a subset of the live cells. Other live cells are allowed around it, including inside its bounding rectangle. A two-cell example is an attacking pair, where the two cells share a row or column. One possible term is the parity of the number of such pairs. A score adds selected terms modulo two.

Equivalently, place a bit x on each cell. For each occurrence, multiply the bits in its cells. The product is one precisely when the whole occurrence is live. Summing over every placement of a shape gives one symmetric polynomial. Selecting shapes therefore gives *every* square-symmetric Boolean polynomial of the stated degree, because multilinear monomials form a basis for functions on the Boolean cube. A constant can be subtracted so that the empty position has score zero. The result about degree five covers all 37 freely selectable terms, and the result about degree six covers all 76.

A winning player may use the board as well as the score to select a reply. For instance the five scores all give zero to a single cell, which is a first-player win. The reply finder below checks that the selected zero-score handover really is losing and can continue to satisfy the rule.

## Proof and independent checks

The first calculation groups all 5×5 boards into **3,014** shapes. It records all legal child shapes. Within a view it tries all column permutations and sorts the rows. A second view exchanges rows and columns. Each identification is an actual relabelling. Increasing cell count gives ordinary P/N status by the normal-play recurrence.

For a P board, the unavoidable targets include the board itself and the union of the targets that the opener can force by the different attacks. At an N board, the responder can choose any winning reply, so take the intersection of the target sets of those replies. These rules are exact. If no attack can force a particular target, the responder can select an avoiding continuation separately after each possible attack. This gives the 95 shapes above.

A score maintained by a winning strategy must be zero on each of those 95 boards. For each board, write a row of bits recording its shape counts modulo two. At degree at most five the resulting matrix has **rank 37**. Its nullspace contains only zero. At degree at most six it has **rank 62** on 76 columns, leaving exactly **16,384 candidate scores**. For each candidate the program then solves the game with a restriction on handovers. On an ordinary P board require score zero and a successful continuation after every attack. On an ordinary N board require some legal reply that hands over a successful P board. These equations leave exactly six candidates including zero.

The independent labelled program checks all **33,554,432** subsets. For each of the 95 target shapes it first tries to win while avoiding *all* labelled placements of that target. All 95 attempts fail. It reconstructs the degree-five matrix using independently permuted labelled monomials and gets rank 37. Finally it expands each listed degree-six score on the whole Boolean cube and confirms that a winning strategy can maintain it. [Shape calculation](src/bin/polynomial.rs) · [Independent labelled audit](src/bin/polynomial_audit.rs) · [Audit output](results/polynomial-audit.txt)

## Play a winning reply

Enter five rows separated by slashes, with 1 for a live cell and 0 for a hole. The program uses the score with the fewest terms. After the three-cell opening above it returns the five cells of row two.

```sh
cargo run --release --locked --offline --bin polynomial -- 5 6 00011/11111/11111/11111/11111
```

To reproduce the enumeration and the separate audit from the repository root, run

```sh
cargo run --release --locked --offline --bin polynomial -- 5 5
cargo run --release --locked --offline --bin polynomial -- 5 6 mandatory
cargo run --release --locked --offline --bin polynomial_audit
```

The recorded polynomial lists use hexadecimal masks on a row-major five-column board. Bit zero denotes the first cell of row one. Each mask stands for all placements of that shape, including transposes, counted once. [Lists and coefficients](results/polynomial.txt)

## What survives beyond five

There is a natural way to use the same score on a new size. Count copies of exactly the same shapes, discarding shapes that do not fit. All five scores work throughout **3×3** under this interpretation.

The five scores also work on **every full even square**. Pair the board by a half-turn and restore this pairing after each reply. The half-turn permutes occurrences of each selected shape. An occurrence fixed as a set would itself inherit a legal cell pairing. The verifier checks that none of the selected shapes admits one. Occurrences therefore come in pairs. This argument also applies on a board with a legal mirror induced by a single global relabelling of rows and columns or a global interchange of axes.

On the **7×7 historical opening profiles**, scores **1 and 2** fail already after the opening singleton. Neither winning reply type restores zero. Scores **3, 4 and 5** each admit a winning zero-score reply to every opening size. [Historical opening data](results/historical-7.txt) · [Lift checks](results/polynomial-audit.txt)

**None of the five survives the whole 7×7 game.** A full check plays every attack against every zero-score winning reply, for each score separately. For all five scores some opening has no reply from which the score can be kept at zero to the end. After a one-cell or three-cell opening there is only one winning reply up to row and column permutation, so the strategy is forced there, and the opener can later break each score. A maintainable score on all odd squares, if one exists, needs shapes larger than six cells or shapes that first fit at side seven. [7×7 results](SEVEN.md)
