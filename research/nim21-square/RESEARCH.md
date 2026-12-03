# Research and verification record

## Question and status

A position is a set of occupied cells. A move deletes any nonempty subset of the occupied cells of one row or one column. A position is P if the player to move loses under optimal play, and N otherwise. The empty board is P. Its Sprague–Grundy value is zero, and for any other board the value is the least nonnegative integer missing from its children's values. P is equivalent to value zero.

The all-width three-row theorem gives the outcome and winning openings of every full 3×n board, and its certificate covers every three-row position with at most three cells in one row. [Theorem and independent verifier](THREE-ROW-THEOREM.md)

The square-specific pairing theorem classifies the odd-square openings that allow a fixed pairing within two replies. There is also a full P/N classification for two exceptional rows and a sharp bound on the shortest cooperative route to a paired board with no empty lines. The arbitrary-odd-order square conjecture remains unresolved by this work. [Main proof](PROOF.md) · [Two rows](TWO-ROWS.md) · [Cooperative distance](PAIRING-DISTANCE.md)

## Baseline and first moves

A first move on a full square is determined up to board symmetry by its size k. Moreover, the option nimbers for distinct sizes are **pairwise distinct** because after a deletion of k cells one can remove another j−k from the same row to reach a representative of size j, whenever k<j. A position and a child cannot have equal nimbers by the mex definition. Consequently, if a counterexample square exists, there is **exactly one winning opening size**. The same observation applies separately to each line orientation on a rectangle.

| Starting board | Full nimber | Nimber after a row opening, in order k=1,2,… |
|---|---:|---|
| 1×1 | 1 | 0 |
| 2×2 | 0 | 3, 2 |
| 3×3 | 0 | 3, 2, 1 |
| 3×5 | 2 | 5, 0, 7, 4, 1 |
| 4×4 | 0 | 1, 9, 7, 4 |
| 5×5 | 0 | 1, 3, 5, 2, 4 |
| 7×7 | 0 | 9, 8, 2, 14, 5, 3, 4 |

Through 5×5 every entry comes from direct mex on **all labelled subsets**. Each child has a smaller bit mask and has already been evaluated. On at most 25 cells a nimber is at most 25 by induction on the number of live cells, so a 64-bit set suffices for mex. On 3×5, removing two cells in a length-five row wins.

For 7×7, the zero in the middle column and **all seven P/N option outcomes** were independently calculated from an empty in-memory table. The seven *numerical option nimbers* and the detailed winning replies for 7×7 were read separately from the historical cache. The fresh solver computes P/N only. This distinction matters when using the opening profiles to form new conjectures. [Direct results](results/baseline.txt) · [Fresh 7×7 output](results/fresh-7.txt) · [Historical 7×7 profiles](results/historical-7.txt)

The reply files list all winning types after a representative first-row opening. For a different row, `other-row(x,y)` counts cells removed in columns hit and missed by the opening. For a column, `hit-col(t,u)` and `intact-col(t,u)` give the number of cells taken in the first row (0 or 1) and the number taken below it. For the original row, the sole parameter is its removal size. A singleton can have two descriptions.

## How the independent 7×7 run works

The outcome search uses an eight-byte board. A row occupies one byte. Generate every nonempty submask of a row, then transpose and repeat for columns. A board wins precisely if some child loses. Identical rows of the current view need only be tried once. Exchanging them is an explicit isomorphism. For cache reuse, the program sorts whole rows and transposes, then chooses the smaller of two such relabelled bitboards as the key. Exact 64-bit board equality is checked by the hash table. Some isomorphic boards get different keys, which costs time but preserves outcomes.

This search uses no component cancellation, no symmetry-to-zero shortcut, no advice from saved nimbers and no external solver library. It caches 70,455,132 nonempty positions on 7×7. The fresh search agreed with uncompressed mex on all 65,536 labelled 4×4 boards. The byte transpose is tested on all 64 one-cell positions. The 6×6 benchmark took 1.08 seconds, stored 359,441 positions and returned P. The 7×7 run took 798.61 seconds and peaked at 3,344,496 KiB. These measurements are for this host. No 9×9 search was launched. [Outcome implementation](src/bin/outcome.rs)

## Optimal number of replies before pairing

For a losing board P let D(P)=0 if a fixed pairing exists, with the empty board included. Otherwise, for each opponent move from P to X, find the best reply from X to a losing board Q. The reply count obeys

```text
D(P) = max over X of [1 + min over losing replies Q from X of D(Q)].
```

All minima are over nonempty sets, by the P/N rule. Restricting to losing Q preserves the minimum because a strategy that guarantees a permanent pairing after one's own reply would win the game, and hence must leave the opponent a losing position. Every recursive call uses fewer cells. Worst-case play can attain the maximum, so this is an optimum in both directions.

One implementation uses the direct mex table for P/N, searches involutions of **cells**, and memoizes the recurrence on relabelled positions. A second fills a table on **every labelled board**, computes N costs by a minimum and P costs by a maximum, and searches involutions of the **row and column vertices** instead. The second pass has no mex input and does not relabel boards. Both use the same labelled legal-move iterator. The separately written 7×7 engine and the upstream comparison check that iterator against other move generators. The two pairing searches also agreed on all labelled 4×4 boards. [Recursive computation](src/bin/distance.rs) · [Bottom-up verification](src/bin/verify.rs)

| First move size | 1 | 2 | 3 | 4 | 5 |
|---|---:|---:|---:|---:|---:|
| 3×3 | 2 | 1 | 1 | | |
| 5×5 | 9 | 8 | 7 | 1 | 1 |

Each minimum counts the second player's first reply. The output includes optimal first responses in one-based coordinates for openings in the first k columns of row 1. For example, after the single cell (1,1) on 5×5, remove (1,2) and (2,2). After an opening of three, clear another whole row. [Optimal responses](results/distance.txt)

## Independent checks of the proofs

- The four-move lower bound was rechecked by separating the only ways a final one-line move can empty both axes. Before that move, either a line was already empty or a perpendicular singleton had to lose its last cell. The graph proof handles components that could use different orientations, empty lines, and single-edge components.
- A separate finite search on 5×5 and 7×7 considered every second-move type after k=1 through n−2. For each it found a third-move witness by trying full lines and single cells. It tested fourth moves with the vertex pairing search or used the fact that a move from an already paired board cannot reach another paired board. The 79 and 200 representative counts include duplicate descriptions. This checks the finite instances independently of the general proof.
- Direct mex verified every assignment to the two exceptional rows on 2×7, 4×4, 4×6 and 6×4. This includes unequal row sizes, odd overlaps, empty rows and completely full rows.
- The 3×3 test reads the actual printed strategy table. It checks that all possible row attacks occur, each reply is legal, and every subsequent move has the listed legal mirror. Transposition covers column attacks. [Check outputs](results/verification.txt) · [Hand strategy](THREE.md)

## Solver audit and historical evidence

The supplied `nim_light` checkout was at commit `2439601d2cfb0bbe4f0f956a13f2d5ee651e6914`. Open corridors encode the requested game. Dead cells remain gaps in a line through which a move can still select other cells. The solver discards empty dimensions, splits the bipartite incidence graph into components, and combines component nimbers by XOR. A line cannot contain edges of different components. Identical independent components therefore cancel in pairs. Rank sorting and per-component transposition operate on actual matrices. Their failure to identify every isomorphic pair can only lose cache hits. Move generation groups genuinely identical row or column patterns, retaining all deletion counts in each class. The optional zero shortcut pairs rows and columns without fixed points and checks incidence compatibility. The shortcut recognizes only a subset of valid pairings. The audit checked these reductions and compared all 4,096 labelled 3×4 nimbers against direct mex. [Pinned solver source](https://github.com/SecretGmG/nim_light/tree/2439601d2cfb0bbe4f0f956a13f2d5ee651e6914) · [Comparison output](results/upstream.txt)

The upstream README reports 49 cells, nimber zero, 16,963,533 completed cache entries, 272.23 seconds and approximately 2.3 GiB of sampled cache memory. A local file contained exactly that number of entries, with legacy magic `NLCACH01`. The current solver writes `NLCACH02`. We read the original file without changing it. Its SHA-256 is `12f0fb97623f67ea7623ea7ba8e61f2cea5b0d20ccb573e260718918496c5641`. The reader reconstructs dense positions whose holes lie in at most two lines and checks consistency of repeated representations. The two sizes and their overlap determine parallel holes. The two arm sizes and occupancy of the intersection determine perpendicular holes. Each such description specifies a board up to relabelling. The timing and memory in the README belong to the historical run. [Upstream README](https://github.com/SecretGmG/nim_light/blob/2439601d2cfb0bbe4f0f956a13f2d5ee651e6914/README.md) · [Legacy file format](https://github.com/SecretGmG/nim_light/blob/c39b508be9f1d06d4f7dc6039183ddc233c950ce/src/evaluator.rs)

## Failed approaches and next question

1. **Pair immediately after any odd-square opening.** Already false for the one-cell opening on 3×3. Two replies suffice there. On 5×5 the minimum after a singleton rises to nine. The general theorem excludes the two-reply plan for all k≤n−2 at all larger odd orders.
2. **Always answer on a perpendicular line.** On 3×3 that works for every opening size. The smallest odd square in the calculation where it fails is 5×5. After three cells in one row, the only winning reply type clears a different whole row. This rules out a strategy made exclusively of perpendicular replies.
3. **Use the same little L after a singleton.** On 3×3 and 5×5 removing two more cells to make three holes in a 2×2 L wins. In the historical 7×7 profile all winning responses to a singleton remove four cells. Likewise the tempting claim that option nimbers on odd squares are always a permutation of 1,…,n survives 3 and 5 but fails in that cache at 7.
4. **Characterize every paired board by a global row/column exchange.** A disjoint 3×3 block with the diagonal removed and a full 4×4 block can use transposition in the first and a half-turn in the second. The full block cannot exchange axes without fixing an edge. The odd block cannot preserve axes without fixing a line. This explains the component-by-component step in the proof.

A concrete next family is the even-by-odd rectangle with **one shortened row**, obtained by clearing a different row after an opening on an odd square. In particular, determine when a full (n−1)×n rectangle with one row shortened to n−k cells is P. On 5×5 that family supplies the unique winning response to k=3. The two-row theorem gives a tractable boundary case when the remaining width is even. Any approach that uses only one reply family will also have to account for openings such as k=1 on 5×5, where clearing a parallel row loses.

## Rules and source search

Jim Ferry's 2002 discussion explicitly names the zero-or-one-bean version Nim21 and clarifies the freedom to choose nonconsecutive beans. The 2014 MathOverflow rectangular-grid question has the same move and normal-play rule. Its answer gives the even-by-even and mixed-parity rectangle strategies and reports 3×3. The general odd-by-odd rectangle claim fails already at 3×5. The all-square conjecture investigated here was supplied by Cedric. [Ferry's discussion](https://groups.google.com/g/sci.math/c/-EHfgnl74_0) · [MathOverflow question and answer](https://mathoverflow.net/questions/186096/removing-pawns-the-game)

Searches for Nim21, Fraenkel's Two-Dimensional Nim, row/column taking games and hypergraph Nim turned up several distinct rules. Ferguson's *Another Form of Matrix Nim* distinguishes the row/column game in its introduction and then analyzes uniform subtraction along a line. In hypergraph Nim with one counter per cell, the exact encoding uses **all nonempty subsets** of each row and column as hyperedges, because a move decreases every pile in its chosen hyperedge. The cited paper treats specified classes of hypergraphs. No general square theorem for these exact rules was located in the sources checked. [Ferguson's paper](https://www.math.ucla.edu/~tom/papers/matnim.pdf) · [Boros, Gurvich, Ho, Makino and Mursic](https://arxiv.org/abs/1804.03692)

## Reproduction

The host ran Linux on an Intel Core i7-9850H with 12 logical CPUs and 31 GiB RAM. Rust and Cargo were 1.95.0, Git was 2.56.1. The independent programs run single-threaded and use no random samples or seeds. Hash-table iteration order does not choose moves.

Run these commands from the repository root on a 64-bit machine. The long command is the fresh 7×7 run.

```sh
cargo test --locked --offline --release
cargo run --locked --offline --release --bin baseline
cargo run --locked --offline --release --bin distance
cargo run --locked --offline --release --bin verify
cargo build --locked --offline --release --bin outcome
/usr/bin/time -f '%e seconds %M KiB' target/release/outcome 6
/usr/bin/time -f '%e seconds %M KiB' target/release/outcome 7
```

The optional upstream audit uses a sibling checkout of `SecretGmG/nim_light` at the pinned revision above. The first build may download its locked dependencies. For the historical profiles only, the last command also requires the matching original cache file. The fresh solver and all proofs are independent of that file.

```sh
cargo build --manifest-path ../nim_light/Cargo.toml --locked --release --lib --target-dir target/upstream
cargo build --locked --offline --release --lib
rustc --edition=2024 -O checks/upstream.rs -L dependency=target/upstream/release/deps --extern nim_light=target/upstream/release/libnim_light.rlib --extern nim21_square=target/release/libnim21_square.rlib -o target/upstream-check
target/upstream-check
cargo run --locked --offline --release --bin cache_openings -- ../nim_light/7x7_nim_light.cache
```

## Allowance at the first checkpoint

The shared weekly Codex meter started at 13% used, leaving 87 percentage points. Half the remainder was 43.5 points, for a ceiling of 56.5% used. Milestone readings were 15%, 17%, 20%, 22% and 24%. The first checkpoint reading of 24% gives an observed account-wide increase of 11 percentage points, well inside the cap. The meter is shared and displays whole percentages, so a more precise per-chat charge is unavailable.

That phase checked the proofs, validated the human strategy and constructive bounds, reran both finite minimax calculations, and recorded the outputs. Construction tests exercise every legal opening size at sides 3, 5, 7, 9, 11 and 21. The source and small output files are tracked in this local Git repository. All computations used the local host.

## Continuation after the first checkpoint

The user reported an earlier 9×9 run on a larger machine. No output or cache for that run was supplied, so this record does not assign an independently verified 9×9 outcome. The `taking_game` checker at `bcd7a39d16f0e8ab4ddd3042cf15da2ec7f71364` searches for an involution pairing nonadjacent live nodes and requires an even count. The three-row theorem gives losing positions with 2n+3 cells at every odd width n≥3. [Checker source](https://github.com/SecretGmG/taking_game/blob/bcd7a39d16f0e8ab4ddd3042cf15da2ec7f71364/src/taking_game/symmetries.rs) · [Computer-assisted proof](THREE-ROW-THEOREM.md)

The discovery run examined all odd widths through 225. A finite local-equation certificate then established the result at every width, and a second verifier checked the candidate P set by enumerating whole moves. The certificate has no empirical extrapolation step. Its starting table may be treated as an untrusted guess, since the finite checks force the unique normal-play outcome. [Finite outputs and commands](THREE-ROW-THEOREM.md)

The two-private-heap theorem gives a separate terminating algorithm for every finite core. It produces both losing and winning odd-cell positions on arbitrarily large square supports, with an explicit period-four formula for the 3×3 core. [General proof and implementation](CROSS.md)

### Testing ways to extend the result to squares

- On 3×n the unique losing length of a partial third row is three at odd widths n≥3. At height five the corresponding row lengths at odd widths 5, 7 and 9 are respectively 5, 5 and 2. A height-based completion rule already fails at width nine.
- At 5×9 both row and column openings win. Thus an argument based only on excluding simultaneous winning axes on all odd rectangles fails. The exact first moves are to remove seven from one row or three from one column. At 5×11 the unique winning row size is again seven, leaving four. Uniqueness follows because row options of different sizes can move to one another. The 5×11 row search stored 71,760,065 boards and ran for 883.47 seconds with a peak of 2,558,112 KiB on this host. [5×9 profiles](results/five-nine-search.txt) · [5×11 row profiles](results/five-eleven-search.txt) · [Independent check of the four-cell position](results/five-eleven-check.txt)
- Simultaneously tripling every row and column does not preserve losing positions in general. Take the disjoint sum of a single cell and a full 2×3. Both have nimber one, so the sum loses. For the 2×3 value, deleting a column gives a losing 2×2 and its full nimber is one by direct mex. Tripling the lines yields a 3×3 and a 6×9. The 3×3 loses, while 6×9 wins by clearing a column. The sum now wins. Thus an induction on composite square orders via line duplication needs a stronger hypothesis than the outcome of a general starting position.

The multiset program represents a column by its row-occupancy mask. Sorted column patterns have a deterministic integer rank. It visits all positions up to the stated width and optional last-row cap and computes the flags from earlier positions. A separate five-row program memoizes actual sorted bit matrices and explores P/N by recursive search. It groups identical columns in a row move, retaining one representative for every possible count within each class. It is checked against labelled mex on every 5×3 position. The independent 5×11 check enumerated 1,298,971,632 multisets with at most four cells in the short row. It confirmed that retaining four is losing for the next player in 189.09 seconds, with peak memory of 1,269,776 KiB. All searches in this continuation are deterministic and use no random seeds.

```sh
cargo run --release --locked --offline --bin five_rows -- all-nine
cargo run --release --locked --offline --bin five_rows -- check-eleven
RUSTFLAGS='-C target-cpu=native' cargo run --release --locked --offline --bin five_rows -- 9
RUSTFLAGS='-C target-cpu=native' cargo run --release --locked --offline --bin five_rows -- 11 rows-only
```

The square-specific gap is now more precise. A proof still needs to rule out a losing partial row of length below n on *equal-sided* odd boards. The rectangular theorem does this for n=3, and 5×9 shows why an argument using oddness and transposition alone is insufficient. A next target is the pair of neighboring sizes n×n and n×(n+2), where the equality of the dimensions is lost in a controlled way.

## Allowance at final verification

The shared weekly meter advanced from 13% to 36% across the earlier recorded milestones. Its reporting window then changed. Readings in the new window went from 0% to 12% by final verification. Together these readings account for 35 percentage points of observed increases, against an original allowance of 43.5 points. The meter gives no final reading for the earlier window, so the exact combined charge and compliance with the cap cannot be independently certified. Work stopped with a nominal margin of 8.5 points to allow for that gap and rounding. The final phase used a separate whole-move verifier for the three-row theorem, an independent column-multiset check for the five-row findings, and direct labelled-board regression tests.

## Investigation under the revised weekly budget

The request to continue was interpreted as retaining at least 60% of this week's allowance. The weekly meter read 12% used at the start of this continuation, giving a ceiling of 40% used for the work below.

The square-specific degree strategy lets the opener keep every position after a reply far from the set of paired boards. Its proof uses the number of live cells on a line and the large connected component of the untouched rectangle. A separate graph check recomputed the obstructions at small sizes without relying on the degree-selection proof. [Unbounded delay](DELAY.md)

An independent search over arbitrary partial matchings of the line vertices verified the edit formulas for all two-line hole patterns on sides 3, 5 and 7. The general formulas account for components using different orientations. The geometric optimum can be a losing game move. [Distance proofs and the five-cell versus one-cell example](PAIRING-EDITS.md)

The arithmetic investigation first tested whether the second player could preserve a nonzero sum of cell weights. Full-row and full-column attacks already obstruct many candidate weights on 3×3. On 5×5, attacking all but one cell in a line forces a specified 4×4 subboard. That identity restricts all weights to a finite group of exponent dividing four. Independent exact searches ruled out every remaining nonzero choice, including along a single adaptively chosen winning strategy. [Theorem and exact calculations](ADDITIVE.md)

The next experiment allowed parity scores built from cell patterns. The 95 unavoidable 5×5 handover shapes supply independent equations that eliminate all board-symmetric scores through degree five. Of the candidate degree-six scores, five nonzero ones survive exact constrained play. They all extend to 3×3 and all full even squares. The first-reply test at seven eliminates the two sparsest. The other three are concrete candidates for an odd-square strategy. The missing step is to verify that attacks on their zero-score boards can always be answered by winning zero-score replies on larger odd squares. The parity value alone does not decide the outcome. [Proof, scores and Rust reply finder](PATTERNS.md)

Two other shortcuts failed. Restricting both players to boards with nested rows changes the outcome even on 2×2. A singleton opening then prevents the usual reply to two diagonal survivors. The row/column move family is a simplicial complex, but its faces violate matroid augmentation. Two cells in a row form a face, while a singleton in another row and a third column cannot be augmented by either. Thus the published binary-matroid theorem for simplicial Nim does not settle this game. The Set Nim merge theorem applies to stacks that always appear together in maximal move sets. Distinct cells in a full square do not have that property. [Ehrenborg and Steingrímsson](https://www.ms.uky.edu/~jrge/Papers/Simplicial_Nim.pdf) · [Kadam, Dufour and Heubach, Definition 2.4](https://arxiv.org/html/2604.02587v1)

The shared weekly meter rose from 12% to 35% used during this continuation, an observed increase of 23 percentage points. The same weekly reporting window remained in effect. At final verification 65% remained, five points above the requested floor. The labelled audit, regression tests, Clippy, formatting checks and repeat runs of the certificates passed. Computation was local and deterministic.
