# Which openings allow a fixed pairing within two replies?

**Theorem.** Let the side length n be odd and at least 5. Suppose the first move removes k cells of a line. If k is n or n−1, the second player can establish a fixed pairing in one reply. For every other k, the first player can prevent the second player from establishing a fixed pairing by the end of their second reply.

A board with a fixed pairing is losing for the player about to move. The obstruction in the theorem concerns the method of winning. It leaves the outcome of larger odd squares open.

## What counts as a pairing?

Pair every live cell with a distinct mate. For every legal removal T, require that its set of mates is itself legal and disjoint from T. Removing the mates restores a union of whole pairs. Each future move is covered by the same condition, so the responding player wins. The empty board qualifies. The theorem allows a player to choose a completely different pairing at every candidate stopping point.

Interpret rows and columns as vertices of a bipartite graph and cells as edges. Only vertices incident with a live edge are active. A pairing of the cells induces a permutation of the active vertices which is its own inverse, has no fixed vertex, preserves adjacency, and never pairs adjacent vertices. Here is why this holds even for irregular or disconnected boards.

1. Two distinct cells share a line exactly when their mates share a line. The forward implication follows by taking the two cells together. Applying the mate map again gives the reverse implication. Mates themselves cannot share a line, since taking the two mates together would overlap its response.
2. A maximal set of at least two pairwise collinear cells is precisely the star of a vertex of degree at least two. Once two cells share a row, a cell outside that row cannot share a line with both. The column case is identical. The mate map therefore permutes these stars. At the end of an edge belonging to only one such star, the missing endpoint is a leaf, whose image is determined by the image edge. Isolated one-edge components have to be exchanged in pairs. Match their endpoints across the two components and use the inverse matching on the way back.
3. This constructs a graph automorphism of order at most two. A fixed vertex would have a nonempty star mapped onto itself, violating disjointness for that move. Adjacent vertices exchanged with one another would fix the edge joining them. Conversely, a vertex involution with the stated properties pairs edges. A star and its image are disjoint because their centers are distinct and nonadjacent.

An automorphism between two connected bipartite components either preserves their two sides or exchanges them. The side of each vertex follows from the parity of its distance to any chosen vertex. Different components may use different choices.

## Why four moves leave a large untouched rectangle

**Lemma.** Suppose that every hole of the square is covered by a chosen set of a rows and b columns, with a+b<n. If the remaining board admits a fixed pairing, the connected component containing the untouched rectangle has even numbers of active rows and columns. If also a+b<6 and n is odd, at least one row and at least one column of the original square must be empty.

**Proof.** All intersections of the other n−a rows and n−b columns survive and form a connected rectangle. Write C for its component. An involution cannot exchange C with another component. To do so while preserving sides would require n−a≤a and n−b≤b, since the other component has only touched lines available. To do so while exchanging sides would require n−a≤b. Both possibilities contradict a+b<n.

Within C the involution cannot exchange sides either. Each untouched row would have to be paired with a touched column, since every intersection with an untouched column is present. There are more untouched rows than touched columns. Hence it preserves both sides of C. Its fixed-point-free action pairs the rows of C and pairs its columns, giving even counts.

Counting empty lines too, the rows outside C and the columns outside C therefore each number an odd integer when n is odd. They are all among the a+b touched lines. If a+b<6, at least one of these two odd counts is exactly one. All live cells outside C would then belong to the same line. Since the pairing preserves C, it would have to match those cells among themselves, which is impossible within one line. Thus all lines outside C are empty, including at least one of each kind. ∎

After at most four moves on an odd square of order at least five, the chosen move lines cover every hole and satisfy both inequalities. **To establish a fixed pairing that early, a player must have emptied both a row and a column.** This necessity also applies after two moves on 3×3.

## The two large openings

If k=n, clear any column. If k=n−1, clear the column through the one surviving cell of the damaged row. Both leave a complete (n−1)×(n−1) square. Pair its rows and its columns, or rotate it through a half-turn. This works for every odd n≥3.

For k≤n−2, two moves cannot empty both a row and a column. Parallel moves leave every perpendicular line live. A perpendicular reply can take at most one of the at least two survivors of the first line. The lemma rules out an immediate pairing.

## How to prevent a pairing on move four

Assume k≤n−2. Call the players First and Second. First has opened in row R. We give First a third move against every possible second move. By the lemma it suffices to prevent simultaneous empty lines, or to show that any fourth move producing them leaves a board which cannot be paired.

We use two facts. A full even-by-even rectangle is losing by the mirror strategy. A rectangle of that size with a nonempty set missing from just one line is winning for the player to move because it is an option of the full losing rectangle, every option of which is winning. Such a board cannot have a fixed pairing.

**If every line still contains at least two cells**, remove a cell outside both of the lines used so far. Choose a row and a column unused by the first two moves. Each of these lines has at least n−2 cells before the deletion, so every line still has at least two afterward. A single remaining move can empty its own line, but cannot empty a perpendicular line. This settles all cases with minimum degree at least two.

**Holes confined to one line.** If the damaged line has zero or one survivor, First clears a perpendicular line, choosing the one through the survivor when it exists. Second receives a full even-by-even rectangle and has no move to a paired position. All larger survivor counts were covered above. This case also handles moves with two possible line descriptions.

**Holes in two distinct rows R and U.** The first row R has at least two survivors. Every column has at least n−2. We only need the cases where U has zero or one survivor.

- If U is empty, take one more cell of R. Every column still has at least n−2 cells. To empty a column on move four, Second must clear a column. After dropping U and that column the board is an even-by-even rectangle with holes only in R. At least k of the k+1 holes in R survive. This is a winning position for the next player.
- If U contains just its cell in column F, remove one cell of a third row. Choose it in F if R has any hole outside F. Otherwise choose it outside F. U remains the only line with one cell, and no line is empty. The only fourth move that can empty both axes is to clear F. In the first choice, at least one hole of R survives and the third move disappears. In the other choice, only the single hole from the third move survives. Both give an even-by-even rectangle damaged on one line.

**Holes in row R and column C.** We may assume each has a hole outside their intersection, since the one-line case handles the alternative. R remains live because the second move could take at most one of its original survivors. If C is empty, First clears the rest of R and hands Second the full even-by-even rectangle. Suppose both are live and at least one is a singleton.

Take a cell (i,j) outside R and C, using these two independent choices.

- If C is a singleton supported on a row p different from R, set i=p. Otherwise take any i outside R.
- If R is a singleton supported on a column q different from C, set j=q. Otherwise take any j outside C.

The selected cell is live since the entire rectangle outside R and C is untouched. Its deletion leaves each of its own lines with at least n−2 cells. To empty both axes, Second must either clear the row supporting a singleton C or clear the column supporting a singleton R. Consider clearing the supporting row p of C. If p=R, the even-by-even remainder is missing the cell (i,j). If p differs from R, the third deletion disappears with p, and at least one hole of R survives outside C. Both remainders are winning. The same argument with row and column exchanged covers the supporting column of R. The coordinate choices work simultaneously if both lines are singletons.

This exhausts Second's replies. In every case First either hands over a losing rectangle or prevents a paired board on move four. Together with the large-opening strategy, this proves the theorem. ∎

## Checks on the argument

The untouched-rectangle lemma counts **empty lines too** when taking the parity outside C. It permits different symmetries in different components. The third-move argument uses n≥5 to keep every ordinary line above one survivor. The explicit 3×3 strategy shows why that restriction matters. The Rust checker independently searches for third-move witnesses on 5×5 and 7×7, examining fourth moves with a graph pairing test. Its decision does not assume the untouched-rectangle lemma. [Verification record](RESEARCH.md)
