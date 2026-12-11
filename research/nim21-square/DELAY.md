# How long can the first player keep a mirror out of reach?

**No fixed number of replies suffices on all odd squares.** Start by taking a single cell. For any prescribed number of replies, on every sufficiently large odd square the first player can keep the second player from establishing a fixed pairing throughout those replies. This holds even if the second player may set aside a prescribed number of exceptional cells before looking for the pairing.

On **101×101**, a one-cell opening can keep a pairing out of reach through **six replies**. On **1001×1001**, through **ten replies**, the first player can ensure that even **twenty arbitrary cell edits** would still leave the second player without a pairing. An edit adds or deletes one cell. Neither player gets such edits in the actual game.

The argument is a strategy for delaying a particular winning certificate. The winner of the full odd square remains unknown in general.

## The move to remember

A move in a column can change the number of live cells in each row by at most one. Suppose one row has 30 cells and every other row has either at most 20 or at least 40. Nine consecutive column moves cannot give another row the same degree as that one. With many untouched lines, a mirror must pair rows with other rows in the large connected component. A row whose degree is unique has no partner there.

After every move by the second player, play in a **fresh line in the same direction**. If they played in a column, trim a fresh column to a carefully chosen length. The other direction keeps the protection established earlier. On their next turn they can attack either direction, but the protection in the perpendicular direction survives. At the beginning, odd numbers of active rows and columns provide the same protection.

## Quantitative statement

Let T≥1 and E≥0 be integers. Let n be odd. The first player removes k≥1 cells of one row, leaving s=n−k cells. Sufficient conditions are

```text
n ≥ 2T² + T + 2 + (4T−2)E
s ≥ 2T + E.
```

After **each** of the second player's first T replies, every board within E cell edits of the resulting position lacks a fixed pairing. The first player uses a single strategy for all those replies and all hypothetical edits. In particular, with a one-cell opening and E=0, the guaranteed delay grows at least on the order of the square root of the side length.

A fixed pairing here can be any pairing of live cells that answers every legal move by a disjoint legal move of mates. The second player may choose it after seeing the entire play so far. The theorem also rules out a handover to a paired remainder plus a detached, independently solved endgame on at most E cells, since deleting that endgame would leave a paired board.

## Why rows must have row partners

Represent rows and columns as vertices and live cells as edges. A fixed pairing induces a fixed-point-free involution on the active vertices preserving adjacency and pairing no adjacent vertices. This follows by reconstructing the stars from collinearity of the cells. It also holds for disconnected positions. [Full correspondence](PROOF.md)

Suppose all holes are confined to a touched rows and b touched columns, with a+b<n. The n−a untouched rows and n−b untouched columns contain a complete rectangle. Its connected component has at least 2n−a−b vertices, whereas all other components together have at most a+b. The involution must preserve this component. It must also preserve the two sides of this component. Otherwise each untouched row would need a distinct nonadjacent column as its mate. Only the b touched columns could serve, and n−a>b.

Consequently a pairing needs an even number of rows and an even number of columns in that component. Each row in it needs another row of the same degree, and likewise for columns. When testing a hypothetical set of E cell edits, we may count each edit as touching its column or its row, whichever suits the argument. The total number of touched lines is at most 2T+E<n.

## Establishing protection in one direction

Consider the moment just after the second player's j-th reply, 1≤j<T. Call its direction the row direction for this paragraph. Let a and b be the distinct rows and columns touched in the 2j moves so far. The first player now selects a previously untouched row. At least n−b of its cells are live. After this move there will be at most

```text
q = 2(T−j)−1
Q = q+E
```

further game moves and Q further game moves and edits together. Choose the number D of cells to retain in this row to satisfy

```text
b+Q+1 ≤ D ≤ n−b−Q−1,
|D−degree(U)| > Q for every previously touched row U.
```

Every other untouched row has degree at least n−b. Thus the new row starts more than Q away from *every* other row. As long as subsequent game moves are in columns, any one move can change a difference of row degrees by at most one. A single cell edit can also change it by at most one. The distinguished row therefore stays unique. Of its D surviving cells, at most b+Q lie in columns touched at any time through the edits. A surviving cell in an untouched column puts the row in the large component. A pairing would have to fix this row, which is impossible.

Here are the counts that guarantee a legal D. There are n−2b−2Q−1 integers in the displayed interval and each old row forbids at most 2Q+1 integers. It suffices that

```text
n ≥ 2b + 2Q + 2 + a(2Q+1).
```

Since a+b≤2j, the right side is at most 4T + 2j(4(T−j)−3) + 2E(2j+1). For integral j, the middle term is at most 2T²−3T+1. This follows by completing the square, whose real maximum is 2T²−3T+9/8. Also 2(2j+1)≤4T−2. The stated size bound suffices. The fresh row has strictly more than D cells, so trimming it is a legal nonempty move. The same construction works with rows and columns exchanged.

## Why alternating attacks do not defeat the strategy

Initially, if no further row move occurs, **every row** stays in the large component. Even the opening row has s>2T−1+E cells, more than the number of columns that could subsequently be touched. Thus the component contains an odd number of rows. If no column move occurs, every column meets an untouched row, giving the corresponding odd-column obstruction.

Before each second-player move, both directions have protection conditional on subsequent play using only the opposite direction. On that move the perpendicular protection remains valid, including against edits made at this endpoint. The first player then establishes fresh protection in the direction just played. This move also respects the earlier perpendicular protection. Induction gives the conclusion through reply T. Temporary destruction of one obstruction causes no gap in the other. ∎

The Rust implementation plays the degree strategy against an example sequence and separately tests all opponent move types for the small instances in the log. The latter checker reconstructs connected components, tests for a possible matching of rows to nonadjacent columns, and checks actual degree multiplicities. It does not use the protection interval to decide whether the resulting graph passes. The radius-one run explicitly flips each individual cell in turn.

```sh
cargo run --release --locked --offline --bin delay -- demo 101 1 6 0
cargo run --release --locked --offline --bin delay -- check
```

[Runnable strategy and verification](src/bin/delay.rs) · [Verification output](results/delay.txt) · [Exact cell-edit distances after an opening](PAIRING-EDITS.md)
