# NIM

Taking games: a family of impartial games played on nodes covered by *lines*.
A move takes any nonempty set of remaining nodes that lie together on one line,
and whoever takes the last node wins. Nim heaps, Kayles, grids ("Nim21"),
mazes and arbitrary drawings are all taking games.

## Workspace

| Crate | What it is |
| --- | --- |
| [`crates/impartial`](crates/impartial) | Generic parallel Sprague–Grundy evaluator for *any* impartial game: implement `Component` (options, optional known nimbers and zero certificates) and get memoised, multi-threaded, cancellable nimber computation. Kayles is the bundled example. |
| [`crates/taking_game`](crates/taking_game) | Taking games on hypergraphs (up to 128 nodes): labelled `Position`s, canonical `Part`s, twin-class move reduction, mirror-symmetry certificates, move analysis for bots and hints, and a `Builder` for grids, cuboids, triangles, Kayles, complete graphs and sums. |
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
cancel. Each part is put in a canonical form (colour refinement on the
node–line incidence graph, stored as the sorted line sets of its nodes, with
individualisation for lines refinement cannot separate) and cached. Nodes on
exactly the same lines are interchangeable, so only one move per "how many of
each twin class" is generated. Parts with a line-preserving, fixed-point-free
involution that moves every node off its own lines are won by the second
player by mirroring, so they are recognised as nimber zero without search.
Correctness is cross-checked against exhaustive subset dynamic programming on
grids, triangles, complete graphs, Kayles and random hypergraphs.
