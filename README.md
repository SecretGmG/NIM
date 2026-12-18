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
| [`crates/nim_studio`](crates/nim_studio) | NIM Studio's logic without any user interface: draw games, play them against a person or the bot, and analyse positions. The browser page `blog/play.html` runs it through `nim_web`. |
| [`crates/nim_light`](crates/nim_light) | Terminal maze version: walls split corridors, with an editor, CPU opponent and persistent solver cache. |
| [`crates/nim_web`](crates/nim_web) | WebAssembly bindings of the engine for the [web pages](blog): an article that explains the game and the solver with interactive figures, and NIM Studio, to draw, play and analyse boards in the browser. |
| [`research/nim21-square`](research/nim21-square) | Nim21 research, including [Lean proofs](research/nim21-square/lean), Rust verification tools and resumable searches. |

```sh
cargo run -p nim_light --release                         # the terminal maze game
cargo run -p taking_game --release --example solve -- rect 5 6
cargo test --workspace
cargo bench -p taking_game
sh blog/build.sh && (cd blog && npm run dev)             # the web pages and NIM Studio (play.html) on http://localhost:8000
```

## On the web

<https://secretgmg.github.io/NIM/> has the article "The last one wins" and
NIM Studio (`play.html`): draw a board, play it against a person or the
bot, and analyse it. Both run this
repository's engine as WebAssembly. Every push to `main` rebuilds and
publishes them (`.github/workflows/pages.yml`); [`blog/README.md`](blog/README.md)
describes the one-time setup for building them locally.

Every push and pull request is also checked (`.github/workflows/ci.yml`):
formatting, Clippy without warnings for the native and the WebAssembly
build, and the tests of the whole workspace. The pages workflow builds the
site and runs its tests on pull requests too, without publishing.

## Choosing a solver interface

| Question | Interface |
| --- | --- |
| Which labelled nodes can I take? | Use `Position::is_move` to check a selection and `Position::play` to apply it. Keep the node labels for the UI. |
| What is the nimber? | Pass `position.parts()` to `Evaluator::nimber`. Reuse the evaluator across related positions to share cached results. |
| Can the next player force a win? | Ask `Evaluator::has_nimber(&parts, 0)`. A true result means the next player loses against perfect play. |
| Which move should the bot make? | Use `analysis::bot_move` for one move or `analysis::analyse` to evaluate representatives of the distinct moves. |
| Can I describe many identical nodes without assigning each a label? | Use `weighted_parts` with one line mask and multiplicity per class of interchangeable nodes. |

To check an optimization, compare the same positions on a single thread
before measuring parallel speed. The example reports the result and search
statistics. The test suite compares the solver with a direct subset calculation.

```sh
THREADS=1 cargo run -p taking_game --release --example solve -- rect 5 5
THREADS=1 cargo run -p taking_game --release --example solve -- triangle 5
cargo test --release -p taking_game --test brute_force
```

## From a board to a solver key

A `Position` keeps the labels a player sees. It represents each line as a
bit set over at most 128 nodes. For evaluation, the solver drops redundant
lines and splits the board into independent connected parts. Their nimbers
combine by XOR, so equal parts cancel in pairs and single-line heaps merge
into one heap.

Each connected part has at most 128 lines. Its representation depends on
how the lines intersect.

- **General hypergraphs.** Nodes on exactly the same lines form a twin
  class. A move only needs to specify how many nodes to take from each
  class. The solver labels the line–class incidence graph by colour
  refinement and individualisation. Automorphisms prune both the labelling
  search and equivalent moves. The packed representation stores short
  encodings inline.
- **Grids and mazes.** When lines can be split into rows and columns
  with at most one node at each crossing, the solver can use a bit matrix.
  Up to 8×8 it fits in a single `u64`. The wider representation uses
  sixteen `u16` rows and supports up to 16 rows and 16 columns within
  the position's node limit. Components shrink back to the compact form
  when they fit. The solver sorts rows and columns from both orientations.
  Equivalent boards can produce different keys, costing some cache hits.

The evaluator uses 128-bit fingerprints as cache keys. A collision could
give a wrong answer. A separate, cheaper hash screens for possible cache
hits before expensive labelling. A line-preserving involution that maps
every move to a disjoint reply certifies a zero nimber by mirroring.

Nim Light still reads existing cache files. Components that now use the
wide grid representation have new fingerprints, so the solver recomputes
them on first use. Grids up to 8×8 keep their previous fingerprints.

## Evaluating a position

A part has nimber `t` exactly when its options reach every value below
`t` and none reaches `t`. One option with value `t` therefore suffices
to rule it out. The evaluator shares exact answers and excluded values
between searches. To test a sum, it evaluates the smaller parts and XORs
their nimbers into the target for the remaining part.

Workers try an open option first, then search remaining alternatives in
parallel where useful. They defer work another worker has claimed and
stop sibling searches once a witness settles the question. Cancellation
keeps completed results available for the next query.

With multiple threads, the evaluator can split work at any depth by
default. Call `set_parallel_depth` after setting the thread count to
limit splitting. Only exact nimbers are exported by `entries()`.

The [brute-force tests](crates/taking_game/tests/brute_force.rs) compute
nimbers directly over subsets of small boards. They cover grids, mazes,
triangles, complete graphs, Kayles and random hypergraphs. The research
tools have [separate checks and reproduction instructions](research/nim21-square/README.md).
