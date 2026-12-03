# The closest fixed pairing after an opening

On an odd n×n square, the first player removes k cells from one row. **The minimum number of additional individual cells that must be deleted to obtain a fixed pairing is**

```text
min(n+k−2, 2n−k−1),     1≤k≤n, n≥3.
```

Allowing cells to be added back gives the same minimum. The hardest opening by this measure is unique up to symmetry. Remove **(n+1)/2 cells**, which puts the nearest paired board **3(n−1)/2 edits** away. On 101×101, taking 51 cells leaves a distance of 150. The distance from the untouched square itself is 101.

This measures individual cells. A game move can remove many of them at once. The separate delay theorem concerns the number of actual adversarial moves. [Forced delay](DELAY.md)

## Two ways to see the opening formula

Choose one hole as the top-left diagonal cell by relabelling the columns. Remove the remaining n−1 diagonal cells. For each of the k−1 other holes in the first row, remove its reflected cell in the first column. The diagonal is empty and all remaining cells have their transpose as a disjoint legal mate. This costs n+k−2.

Alternatively, finish emptying the opening row and clear a column. The even (n−1)×(n−1) square costs n−k+n−1 more cells. The proof below shows that every other construction costs at least the cheaper of these two.

## A density threshold for odd squares

**Lemma.** Every paired board on an odd n×n square with fewer than 2n−1 holes has all lines active. Its pairing exchanges the row and column sides of its connected incidence graph.

A paired board has an even number of live cells, hence an odd number of holes. Below the threshold it has at most 2n−3 holes. Two empty lines cost at least 2n−1. If exactly one row were empty, the remaining (n−1)×n rectangle would have at most n−3 holes. Its rows share neighbors and its columns are all active, so it is connected. Its unequal side sizes prohibit exchanging sides, and the odd side prohibits pairing within sides. The same reasoning excludes an empty column.

With every line active, two separate components would require at least 2n−2 holes. Indeed, one component on a rows and b columns has a(n−b)+b(n−a) missing cross-edges, where 1≤a,b≤n−1. This expression is minimized at a corner of that range and its minimum is 2n−2. Thus the graph is connected. Its involution cannot pair an odd number of rows among themselves, so it exchanges sides. ∎

A side-exchanging involution pairs each row i with a column f(i), for a bijection f. Their intersection must be absent, since a cell cannot be its own mate. After relabelling f as the diagonal, the board must also be symmetric under transposition. Conversely every such board has a pairing. This proves that the densest paired boards on an odd square have exactly n holes, forming a perfect matching, and that every such matching works. More generally, if the starting holes are k nonattacking cells, their exact edit distance to a pairing is n−k. Extend those holes to a full diagonal.

## Any holes in one row and one column

This includes the position after every perpendicular reply. Let p be the holes in the chosen row *outside* the intersection, q the holes in the chosen column outside it, and c be 1 if the intersection is missing and 0 otherwise. Put h=p+q+c. The distance is the least of

| Construction | Individual cell edits |
|---|---:|
| Empty the chosen row and column | 2n−1−h |
| Pair the chosen row with the chosen column and reflect | n+abs(p−q)−c |
| Pair the chosen row with a different column and reflect | n+h−2(1[p>0]+1[q>0]) |

Here 1[p>0] equals one if p is positive and zero otherwise. Every construction can use deletions alone.

To prove optimality, a target with at least 2n−1 holes costs at least 2n−1−h, even allowing additions. Emptying both lines attains this cost. Every target with fewer holes is a transpose pairing by the density lemma. For a particular relabelled diagonal, let d be the number of holes on it and u the number of off-diagonal reflected pairs with both entries missing. One must remove n−d diagonal cells and repair h−d−2u mismatched pairs. Deleting the surviving member of each pair suffices.

If the chosen row is paired with the chosen column, then d=c and at most min(p,q) off-diagonal hole pairs can match. A bijection of the other lines attains that maximum. Otherwise any reflection of a hole of the chosen row is in a different column, where the only possible matching hole is the diagonal cell in the chosen row itself. The same holds for a hole of the chosen column. Thus u=0 and at most one hole of each nonempty arm can be put on the diagonal. The two choices use different rows and different columns, so both can be made. These are exactly the three costs in the table. ∎

For a single opening, take the chosen column through an opening hole and substitute (p,q,c)=(k−1,0,1). The two linear costs intersect at k=(n+1)/2, giving the stated maximum.

## What one free reply buys

Let s=n−k be the number of survivors in the opening row. Among **all** second moves, the least distance remaining is **max(0,s−1)**. If s>0, clear a column through a survivor. The s−1 other survivors are all that separate the board from an even square. If s=0, clear any column.

For the lower bound take s≥2 and suppose there are at most s−2 further single-cell edits. If the reply is in a column, charge each edit to its column. Fewer than s columns have been touched, so the opening row, and likewise every other row, still meets an untouched column. All n rows belong to the large component. At most 2+(s−2)<n lines cover the holes, so this component must preserve its two sides under a pairing. Its odd number of rows rules that out. If the reply is in a row, charge all edits to rows. Every column meets an untouched row and the odd number of columns gives the same obstruction. [Large-component argument](DELAY.md)

On 5×5 after taking three cells, the nearest possible reply leaves a distance of one. The only **winning** reply clears a different row. Its distance is five by the parallel formula below. In particular the geometric optimum and the game-theoretic optimum can select completely different moves. [Winning-reply enumeration](results/baseline.txt)

## How to handle replies in a parallel line

Together with the cross formula this covers **every board after two moves** on an odd square. Suppose two rows have hole sets A and B, with sizes a and b. Permit either set to be empty. Choose distinct columns i,j and score one point for each of the following conditions that holds.

- i lies in A.
- j lies in B.
- j lies in A and i lies in B.

Let v be the maximum score. Only the four membership types of a column matter, so sixteen tests suffice at every size. The distance is the lesser of

```text
n+a+b−2v
2n−1+2 max(0,min(a,b)−1)−a−b.
```

**Why these two possibilities suffice.** Extend the involution on the active line vertices to a matching on all 2n line vertices by pairing inactive vertices arbitrarily. Their number is even. Let r row vertices have a column mate. The remaining rows have row mates and the remaining columns have column mates. Thus r is odd. All live cells lie in two disjoint blocks. The (n−r)-square block preserves sides and the r-square block exchanges them. In the second block its matched diagonal must be empty. Consequently at least F(r)=2r(n−r)+r cells of the whole square are absent. This accounts for pairings using different orientations in different components. It allows initially inactive lines too.

For r=n the entire target uses transposition. The two damaged rows are paired to i and j. Their diagonal holes and the only possible doubly missing reflected pair contribute precisely the three points above. The repair count n+a+b−2v follows as for the cross.

For r=1, one row and one column are empty. Inside the remaining square, at least one damaged row remains, with at least max(0,min(a,b)−1) holes. Its distinct row mate has equally many. To attain the bound, empty the more damaged row and a column through a hole of the less damaged row when one exists. Pair that remaining damaged row with an ordinary row, and pair the remaining columns arbitrarily. Delete the mates of its holes. This gives exactly 2n−1+2 max(0,min(a,b)−1) total holes.

For 3≤r≤n−2, concavity gives F(r)≥min(F(3),F(n−2))=5n−10 for n≥5. At n≥7 this is at least 4n−3, the largest total hole count in the r=1 construction. No such block can improve the repair cost. At n=3 there is no intermediate odd r. At n=5 the same comparison works unless a=b=5. In that case the r=1 construction costs seven deletions. A cheaper r=3 target would need exactly five edits, since it has at least fifteen holes and an even live count. Those edits would all be deletions and would attain the full capacity of both blocks. Such a target has all five rows live, whereas the source already has two empty rows. This excludes the last case. ∎

The two-block argument also explains why additions never improve the optimum for **any** starting board. For each candidate line matching, each eligible two-cell orbit is either kept as a whole or omitted. If one cell of the pair is missing, deleting its mate costs as much as filling the hole. All ineligible cells must go. Taking the best matching preserves the equality of the two distances.

## Verification

The Rust check enumerates partial matchings of the actual **row and column vertices**, allowing axes to be mixed across components and unmatched lines to be inactive. For each matching, live cells can be kept in complete two-cell orbits whose two members lie in different rows and columns. It maximizes the number of retained cells for each starting shape. Choosing a single cell edit for every mismatched orbit is also optimal when additions are allowed. A separate 3×3 test enumerates all 512 target boards, tests pairings directly on their **cells**, and compares the unrestricted Hamming distance and the deletions-only distance.

```sh
cargo run --release --locked --offline --bin pairing_edits -- check
cargo run --release --locked --offline --bin pairing_edits -- opening 101 51
cargo run --release --locked --offline --bin pairing_edits -- parallel 5 3 5 3
cargo test --release --locked --offline --bin pairing_edits
```

[Source](src/bin/pairing_edits.rs) · [Checked sizes and counts](results/pairing-edits.txt)
