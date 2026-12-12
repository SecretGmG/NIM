# NIM

Taking games: a family of impartial games played on nodes covered by *lines*.
A move takes any nonempty set of remaining nodes that lie together on one line,
and whoever takes the last node wins. Nim heaps, Kayles, grids ("Nim21"),
mazes and arbitrary drawings are all taking games.

## Workspace

| Crate | What it is |
| --- | --- |
| [`crates/impartial`](crates/impartial) | Generic parallel Sprague–Grundy evaluator for *any* impartial game: implement `Component` (options, optional known nimbers and zero certificates) and get memoised, multi-threaded, cancellable nimber computation. Kayles is the bundled example. |
| [`crates/taking_game`](crates/taking_game) | Taking games on hypergraphs (up to 128 nodes): labelled `Position`s, `Part`s in normal form (canonical in general, bit matrices for rectangles and mazes), twin-class move reduction, mirror-symmetry certificates, move analysis for bots and hints, and a `Builder` for grids, cuboids, triangles, Kayles, complete graphs and sums. |
| [`crates/nim_studio`](crates/nim_studio) | Bevy desktop app: draw games, play them against a person or the bot, and analyse positions interactively. |
| [`crates/nim_light`](crates/nim_light) | Terminal maze version: walls split corridors, with an editor, CPU opponent and persistent solver cache. |
| [`research/nim21-square`](research/nim21-square) | Proofs and dependency-free verification programs about Nim21 on squares and three-row rectangles. |

```sh
cargo run -p nim_studio --release                        # the drawing app
cargo run -p nim_light --release                         # the terminal maze game
cargo run -p taking_game --release --example solve -- rect 5 6
cargo test --workspace
cargo bench -p taking_game
```

The studio needs Rust 1.97.1 or newer (Bevy 0.20).

## How the solver works

A position splits into connected parts whose nimbers XOR together; equal parts
cancel and single lines (Nim heaps) merge into one heap. Nodes on exactly the
same lines are interchangeable, so a part is stored as its *twin classes*, each
a line set with a count, and only one move per "how many of each class" is
generated. Each part gets an exact canonical form by individualisation and
refinement (as in nauty): colour refinement on the line–class incidence graph,
then a search over the lines refinement cannot separate, pruned by the
automorphisms it finds. Those automorphisms also prune moves: only one line
per orbit is played, and a move is skipped when a symmetry maps it to a
smaller one. The cache is keyed by a 128-bit fingerprint of the canonical form
(collisions are possible in principle, at odds of about 1e-21 for a billion
entries). A connected part may have at most 128 lines. Parts with a
line-preserving, fixed-point-free involution that moves every node off its own
lines are won by the second player by mirroring, so they are recognised as
nimber zero without search.

Parts whose lines fall into rows and columns (every node on at most one of
each, as in rectangles, mazes and everything reached from them) take a faster
path. Up to 8×8 such a part is a 0/1 matrix in one `u64`, so moves and
splitting are bit operations, and its key is the matrix with rows and columns
sorted by their bits until nothing changes, from both orientations. That is
not canonical (the same game can end up in a few forms, costing some cache
hits), but it is far cheaper than exact labelling, and rectangles solve 3–6×
faster than they would through the general path. Moves stay in this form;
other games never use it.

The search is lazy. To decide whether a part has nimber t it looks for one
option with nimber t, and only examines every option of parts that really
have it; the nimber of a position is found by asking about 0, 1, 2, … in turn,
and the bots only ever ask about 0. Most positions are settled by an option
that is already cached, so options are first screened by a cheap hash that
ignores labels and are only canonicalised if some cached part matches it.
The cache remembers both nimbers and values a part was shown not to have. The
smaller parts of sums are evaluated exhaustively. Both searches run on all
cores: the first option of a position is searched alone and the rest in
parallel, abandoning them once one settles the question, and positions
another worker is busy with are postponed instead of repeated.

Correctness is cross-checked against exhaustive subset dynamic programming on
grids, sparse grids and mazes, triangles, complete graphs, Kayles and random
hypergraphs, and every position of a 4×4 grid is checked to get the same
nimber through both paths.
