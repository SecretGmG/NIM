# Two long lines and an arbitrary finite core

Consider a board of any size, with a fixed row and a fixed column. Keep an arbitrary finite arrangement of d cells as a core. Attach x new cells to the row in fresh columns and y new cells to the column in fresh rows. Thus a move can reduce one of the two extra counts, possibly while taking core cells in the same line. It cannot reduce both extra counts at once.

**Theorem.** Every losing position has |x−y|≤d. For each fixed core, the P/N pattern is eventually periodic when both x and y increase together. The threshold and period are computable by a terminating procedure.

This also handles every board with at most k cells outside the union of a chosen row and column. Put those k cells in the core, along with the cells of the two lines sharing a row or column with them and the intersection of the chosen lines if present. There are at most 3k+1 cells in that core. All remaining cells are attachments of the required kind.

## Example on square supports

Start from a full 3×3. Add x private cells to its first row and y private cells to its first column. The resulting position is losing precisely when

- x=y=t,
- t differs from 1, and
- either t<6 or t has residue 0, 1 or 3 modulo 4.

In particular, if the resulting support is an odd n×n square, it is losing for n=5 and for every n≥3 with n≡3 modulo 4. It is winning for n≥9 with n≡1 modulo 4. All these boards are connected, symmetric across the diagonal, and contain an odd number of live cells. For example, lengths t=4 and t=6 give opposite outcomes. Only the initial 3×3 block is full. This example gives a way to certify odd losing positions even when a cell-pairing certificate is impossible.

## Proof of the band bound

Prove the bound simultaneously for every subposition of the finite core. First induct on its number d of surviving core cells. For the assertion that x>y+d always wins, induct also on y for this particular core. Exchange the roles of the two heaps for the other inequality.

Fix x>y+d and consider the comparison position with extra counts (t,y), where t=y+d. If it loses, reduce x to t. If it wins, take a move from it to a losing child. We show that the same child is reachable from (x,y).

A move that touches the core and keeps t fixed leaves a core of size at most d−1, and the second count is at most y. The resulting gap is at least d, so this child cannot lose by the outer induction. A move that leaves the core intact and reduces y keeps t>y′+d, so that child cannot lose by the inner induction. Every remaining possibility reduces the first count. Include the x−t additional cells in that same row move. This reaches exactly the losing child. The argument covers the empty core too. ∎

## Why a finite period must exist

Use the original d as a common bound for all subcores. At each h=min(x,y) record a layer of bits, one P/N bit for every subcore and signed offset x−y between −d and d. Outside that band the outcome is already known.

Inside the band a move to another position in the band can decrease one attachment count by at most 2d. Once h≥2d, all these possible decrements are available regardless of h. Hence the next layer is determined by the preceding 2d layers by a rule independent of h. Within the same layer, a legal move either reduces the subcore or, for a pure heap move, decreases the absolute offset. Ordering entries by subcore size and then by absolute offset resolves these dependencies. The cases d=0 are exactly two ordinary heaps, which lose precisely at equal sizes.

There are finitely many blocks of 2d successive layers. Generate them until a block repeats. The fixed transition rule then repeats forever. This shows both existence and computability of the period. ∎

## Verification of the example

For the 3×3 core, d=9. The program solves all 512 subcores on a finite square of attachment counts. For each subcore it first marks pairs from which some core-changing move reaches a losing child. If the move lies on an attachment line, the corresponding private count can decrease on the same move. Among the unmarked pairs the remaining moves decrease x alone or y alone. Scanning x upwards, the first available y not used at an earlier x gives the unique losing pair in that row if it exists. Every earlier y was blocked or had a losing child at a smaller x. Every later y can reach the selected pair. This also proves the scan on a bounded square is exact because moves never increase x or y.

The program checks that the 18 layers starting at h=7 equal the 18 starting at h=11, including every subcore and every offset in the band. Their next layers therefore agree, proving period four from h=7 onward. A finite check of the prefix and one period gives the displayed formula. A separate test compares all subcores with zero through two cells on each attachment against direct mex on labelled boards.

```sh
cargo run --release --locked --offline --bin cross
cargo test --release --locked --offline --bin cross
```

[Verifier](src/bin/cross.rs) · [Result](results/cross.txt)
