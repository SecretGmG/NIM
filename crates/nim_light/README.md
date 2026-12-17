# Nim Light

Nim Light is a lightweight terminal implementation of a maze-restricted
hypergraph Nim variant.

The UI uses a compact maze board: live nodes are cells, and walls split
horizontal or vertical corridors. A move removes one or more live nodes from a
single corridor. The last player to move wins.

A maze is a taking game on a hypergraph, so solving is left to the shared
engine crates: the maze is compiled into a `taking_game::Position` whose nodes
are the live cells and whose lines are the corridors, and nimbers come from a
`taking_game::Evaluator` (the parallel, cached Sprague-Grundy search of the
`impartial` crate, with normal forms, the fast grid path for rows and columns,
and mirror-symmetry shortcuts handled by the engine). The solver supports up to 128 live cells; larger mazes can be
edited and played, but the CPU then plays random moves.

## Features

- Human vs human play.
- Human vs solver CPU play, with either side moving first. The CPU plays a
  winning move when there is one, otherwise the smallest move.
- Level editor with live solver statistics.
- Board save/load in a plain-text format.
- Random-access maze editing for nodes and walls.
- Double-space corridor sweep selection.
- Shared cache across editor and solver CPU gameplay.
- Manual cancellation for long CPU/evaluator runs.
- Adjustable solver thread count.
- Cache save/load from the terminal UI.

## Running

```bash
cargo run --release -p nim_light
```

Use release mode for solver work. Debug builds are useful for development but
are much slower for larger positions.

```text
nim_light [--cache PATH] [--maze PATH]
```

`--cache` and `--maze` choose the files behind `S`/`L` and `W`/`R` in the
editor (by default `nim_light.cache` and `nim_light.maze` in the current
directory). A board file named with `--maze` that already exists is also the
starting board. Files are written to a temporary sibling and then renamed, so
a failed save keeps the previous file. Ctrl+C quits from every screen.

## Game controls

```text
arrows / hjkl   move cursor
Tab             switch corridor axis
Space           select / deselect the node under the cursor
Space Space     select / deselect the whole corridor
Enter           take the selection
Esc             clear the selection
r               rematch (after the game)
m               return to menu
q               quit
```

While the CPU thinks, Esc or `x` cancel its search (finished cache entries
are kept); Enter then lets it think again and `x` makes it play a random move.

## Editor controls

```text
arrows / hjkl   move cursor
Tab             switch edit target
Space           toggle selected node/wall
n               compute nimber (Esc / x cancel, q quit)
c               clear cache
S               save the cache to nim_light.cache
L               load cache entries from nim_light.cache
W               write the board to nim_light.maze
R               read the board from nim_light.maze
[ / ]           decrease / increase solver threads, keeping the cache
+ / -           resize rows
< / >           resize columns
r               reset to demo board
o               reset to open board
m / Esc         return to menu
q               quit
```

The solver line shows the thread count, the number of cached positions, the
number of expanded positions and, while a computation runs, expansions per
second and the elapsed time. Cancelling keeps every finished cache entry.

## Cache file format

`nim_light.cache` is little endian: the magic `NIMCACH4`, the entry count as a
`u64`, then for each entry the 128-bit `taking_game::Fingerprint` of its
part as two `u64`s and its nimber as a `u32`. Older evaluators reserve the
high bit, so saving fails if a nimber exceeds 2³¹ − 1. The previous file
survives a failed save. Loading validates the file structure before inserting
any entries. The format has no checksum, so only load trusted caches.

## Board file format

`nim_light.maze` is the board drawn in ASCII, as the editor shows it:

```text
+---+---+---+
| o | o   x |
+   +---+   +
| o   o   o |
+---+---+---+
```

`o` is a live node and `x` a taken one; `|` and `---` are walls and spaces
open passages. Trailing whitespace is ignored, so hand-edited files still
load. A malformed file is reported with its line number and leaves the board
unchanged.
