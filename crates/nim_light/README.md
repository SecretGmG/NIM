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
- Human vs solver CPU play. The CPU plays a winning move when there is one,
  otherwise the smallest move.
- Level editor with live solver statistics.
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

## Editor controls

```text
arrows / hjkl   move cursor
Tab             switch edit target
Space           toggle selected node/wall
n               compute nimber (Esc / x cancel, q quit)
c               clear cache
S               save the cache to nim_light.cache
L               load cache entries from nim_light.cache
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
part as two `u64`s and its nimber as a `u32`. Loading reads the whole
file before inserting anything, so a corrupt file leaves the cache untouched.
