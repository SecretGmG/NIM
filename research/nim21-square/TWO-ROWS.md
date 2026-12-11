# Two exceptional rows

**Theorem.** Take any board of exactly two rows. The position is losing for the next player precisely when the two rows have the same number of live cells and the number of columns occupied in **both** rows is even.

The same test works after adjoining any even number of completely full rows, provided the width is even. Thus it classifies *every* position obtained by damaging only two designated rows of an even-by-even rectangle. The opponent remains free to play in every row and column.

For example, on two rows, `1110 / 0111` is losing. Each row has three cells, and they meet in two columns. The two outer columns can trade places, the two middle columns can trade places, and the two rows can trade places. Together these exchanges pair every cell on the board.

## Proof

For a board of just two rows one may append an empty column to make the width even. This changes no move. For the version with extra rows, start with the stated even width.

Let A and B be the sets of occupied columns of the two exceptional rows. First suppose |A|=|B| and |A∩B| is even. Pair the A-only columns with the B-only columns, which are equally numerous. Pair the common columns among themselves. The number of columns in neither set is even, since the width is even and all the columns already used number an even integer. Pair these remaining columns too.

Exchange the exceptional rows and pair up the extra full rows. Applying the row and column exchanges together sends each live cell to a live mate in a different row and column. Every move can be answered by taking the mates. This proves the losing direction, including when the board is empty.

For the converse, a player can reach the condition in one move.

- For equal row sizes and odd overlap, take both exceptional cells from one common column. The sizes stay equal and the overlap drops by one.
- For unequal sizes, let d>0 be the excess in the larger row. It has at least d exclusive cells. If the overlap is even, take d exclusive cells in that row. If the overlap is odd, take one common cell in that row and d−1 exclusive cells there. The sizes now agree and the overlap is even.

The extra full rows remain available to both players throughout play. Their pairing is what justifies the first direction after any kind of move. ∎

**Opening consequence.** On an even-by-even rectangle, suppose the opener removes columns X of one row. A reply removing columns Y in a *different* row wins exactly when |Y|=|X| and |X∩Y| is even. Indeed the number occupied in both exceptional rows is width−|X|−|Y|+|X∩Y|. When the removal sizes agree this has the parity of |X∩Y|. This gives every winning reply on a different parallel row, including replies that depend on the opening.
