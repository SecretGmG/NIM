# What must happen on move three?

Suppose removing k cells wins on a full n×n square. Fix one such opening and a winning strategy. A P position is one where the player to move loses. The strategy must leave P on its second turn, after three moves in total.

**The number of different shapes the strategy needs at that point grows at least linearly with n**, even if rows and columns can be permuted and the board transposed. For k ≥ 2 the opponent can also force the holes to require exactly three lines. These are necessary conditions. Neither rules out a winning opening on its own.

## A bound that grows with the side length

Call the opening A and rotate the board so A is in a row. For each integer m from 4 to n, except k−1, k and k+1, choose a reply B taking m cells of a different row. Let M count these choices. For k = 2 choose B to include both columns of A.

The strategy needs at least **⌈M/2⌉ shapes for k ≥ 2** and **⌈M/4⌉ for k = 1**. In particular M ≥ n−6. For example on 101×101, a winning opening of size 51 would require at least 48 shapes after three moves.

To see why, write C for the winning continuation. It cannot be confined to B's row. Otherwise the opponent could have taken B and C together immediately after A, moving from P to P.

In the final hole pattern mark every line with at least four holes whose count is neither k nor k+1.

1. B's row is marked. Its count d is m or m+1 because C can hit it at most once. Thus a marked line offers at most two possible values of m.
2. At most two lines are marked. Any line outside the three played lines has at most three holes. If C uses A's row, only the two rows can be marked. Otherwise A's row has k or k+1 holes.
3. Consequently a shape covers at most four values of m. This already proves the singleton bound.

For the stronger bound, only shapes with two marked lines need attention.

- **Parallel marks.** C must be a row move, so B's count is exactly m. There are only two marked counts.
- **Perpendicular marks.** They must be B's row and C's column. All holes outside the marked lines come from A. If there are at least two, their common row fixes the direction of B, leaving at most two values of m. There are at least k−1 such holes. The only remaining case for k ≥ 2 is k = 2 with one outside hole. Then C's column goes through the other hole of A. By our choice of B that column already has a hole in B's row, so C cannot add one there. Again m is exactly one of the two marked counts.

The argument counts shapes for **one fixed opening**. It uses only the sizes and relative directions of lines, so relabelling cannot evade the bound. For small boards the [weighted finite tests](ESCAPE.md) give better numbers.

## A reply forcing three lines

Assume 2 ≤ k < n. Choose a column through a survivor in the opening row. Take k cells in that column, leaving the crossing live. Call this reply B.

By symmetry, B would also have been a winning opening. The [double-opening argument](lean/NimSquare/Escape.lean) excludes C confined to either original line. A legal C must therefore take some cell z outside both lines. It cannot also take the crossing.

Select a hole of A outside z's column and a hole of B outside z's row. Both choices exist because k ≥ 2. These two holes and z have distinct rows and distinct columns. No line covers two of them. The three moves themselves supply a cover by three lines.

[Lean](lean/NimSquare/Third.lean) checks the existence of this P position with minimum cover size three, taking the first row and column as representatives. The counting arguments on this page are hand proofs.

## Counting labelled positions

Over **all** openings of this size there are n² × C(n−1,k)² perpendicular tests, where C denotes a binomial coefficient. Choose the crossing, then the two k-subsets. A final hole pattern can arise from at most two tests.

For a fixed crossing, recover both subsets uniquely. Each arm has k or k+1 holes. If an arm has an extra hole, it lies on the line through any exterior hole perpendicular to that arm. Discard it.

To count crossings, suppose C is a row move, transposing if necessary. Only the opening row and C's row can have at least two holes. Any column other than B's with at least two holes has a hole in **both** those rows. Such a column cannot contain a live crossing with either eligible row. Hence the pattern offers at most two possible crossings, even if another explanation exchanges the roles of rows and columns.

So there must be at least **⌈n² × C(n−1,k)² / 2⌉ labelled P positions** of this kind. On 9×9 with k = 4 that gives 198,450. For one fixed opening there are (n−k) × C(n−1,k) tests, giving at least 175 labelled positions in that example. These counts include symmetry copies and do not imply that many different strategies.

## Finite checks

The [parallel check](src/bin/probes/nine.rs) tests the bound on reply sizes on 9×9 for every overlap allowed by the construction. It groups even the continuations that might lose by a symmetry-invariant profile. The [perpendicular check](tests/third_line.rs) enumerates all labelled tests through 5×5, verifies the two-test limit and tries every two-line cover. These checks use no cached outcomes.

```sh
cargo test --release --locked -p nim21-square --bin probes --test third_line
```
