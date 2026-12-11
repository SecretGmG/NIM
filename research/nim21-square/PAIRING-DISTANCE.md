# How soon can a pairing appear while every line stays live?

Here the players cooperate to reach a board on which the player about to move faces a fixed pairing. This measures which boards are reachable. The adversarial question, where the first player tries to prevent a pairing, has a different answer. [Forced play](PROOF.md)

**Theorem.** Start with an odd n×n square, n≥3, and remove k cells from one row, 1≤k<n. Throughout the sequence every row and column must keep at least one live cell. The minimum total number of moves, including the specified opening, is as follows.

| Side | Opening size | Minimum moves |
|---|---|---:|
| 3 or 5 | any allowed k | n |
| odd n≥7 | n−3 through n−1 | 6 |
| odd n≥7 | 1 through n−4 | 7 |

## Lower bound

Write a,b for the numbers of distinct rows and columns used in the moves, assigning a singleton move to either of its lines. If the total is less than n, the untouched-rectangle lemma gives a component C with even numbers of rows and columns. With every line active, the lines outside C include an odd number of each kind. They support a union of components closed under the pairing. They cannot occupy a single row or a single column, as all their cells would then share a line. Hence at least three rows and three columns are outside C. All six are among the touched lines. [Untouched-rectangle lemma](PROOF.md)

This proves a lower bound of min(n,6). If n≥7 and six moves suffice, the touched lines must be exactly those three rows and three columns outside C, each used once. The opening row has to lose all n−3 intersections with the untouched columns. Only the opening move can remove those cells, so k≥n−3. For a singleton opening one may assign it to the opening row throughout this argument.

## Constructions attaining the bounds

For n=3 or 5, relabel the columns so that one opening hole is (1,1). The final holes will be the diagonal and the reflected copies of all the other opening holes, alongside the opening holes themselves. In each row i>1 remove its diagonal cell and also (i,1) if (1,i) was removed initially. This takes exactly n moves. The result is symmetric under transposition and has an empty diagonal. Each legal move and its reflection are disjoint. Every line remains live because the first row retains n−k cells, and each other row loses at most two. Symmetry gives the same conclusion for columns.

For n≥7, designate three rows (including the opening row) and three columns as a 3×3 block. The desired components are that small block and the full (n−3)×(n−3) square on the remaining lines. Clear both rectangles connecting the two blocks. This takes one move in each of the three designated rows and each of the three designated columns. Each such move removes n−3 cells across the boundary and may also remove cells within the 3×3 block.

Inside the small block, delete the diagonal. For k=n−3, assign its first diagonal deletion to a column move. For k=n−2, include it in the opening row move. For k=n−1, include the first diagonal cell and one off-diagonal cell in the opening, and remove its transpose as well in a later move. Assign every remaining internal deletion to its row or column when that line is swept. The chosen opening fits by relabelling the columns. The small block retains a live cell on every line and can pair by transposition. The large even square pairs by a half-turn. Because the components occupy disjoint rows and columns, a move cannot attack both.

For k<n−3, put all k opening holes outside the chosen 3×3 block in the first row. Use a second move to finish clearing that row across the boundary. The k=n−3 construction now applies with its opening split in two. All constructions only delete cells, so activity of every line at the end also guarantees it throughout. ∎
