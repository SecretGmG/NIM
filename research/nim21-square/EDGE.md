# Saving and resuming the 7×9 search

The `edge` binary solves normal-play outcomes for boards fitting in **seven rows and nine columns**. A P result means the player to move loses. N means they win. A rectangle can be transposed to fit. This solver cannot handle the full 9×9.

From the repository root, try a 5×9 with two cells left in the first row. Each number is a decimal row mask with a bit set for each live cell. Omitted rows are empty.

```sh
cargo build --release --locked -p nim21-square --bin edge -j 2
export RAYON_NUM_THREADS=4
target/release/edge --seconds 120 --board 3,511,511,511,511
```

**Press Ctrl-C once and wait for `checkpoint ready` before closing the process.** The default file is `research/nim21-square/.local/clean.cache` in the source checkout used to build the binary. Its directory is created automatically. Use `--cache PATH` to select another file or `--no-cache` for an in-memory run. If you imported a legacy file, omit `--recover-prefix` on all later runs.

Run the same command again to reuse completed positions. The solver restarts the query, so a previously solved root still in the cache needs zero new evaluations. A search interrupted within a branch revisits its unfinished ancestors. Evicted positions may need fresh work. Omit `--board` to survey openings on a series of rectangles, stopping each orientation at the first P result. [Partial survey](results/edge-partial.txt) records the earlier run before recovery. No conclusion follows for unlisted openings.

## Costs and interruption

- Allow 12 GiB of RAM for the table plus overhead. Checkpoint size is 768 MiB of occupancy masks, two bytes per occupied slot and 49 bytes of metadata. Allow up to 25.5 GiB on disk for an old and new file together. The optional raw import needs separate space.
- By default the solver saves about every 15 minutes during search and saves changes on normal exit, Ctrl-C, SIGTERM, SIGHUP or a time limit. A stopped search exits unsuccessfully even if the save succeeded. Wait for the `saved` message. The time limit excludes initialization, loading and the final write. A periodic write can delay handling the limit.
- A forced kill can lose work since the last completed save. A lock prevents two writers sharing the same checkpoint. The solver writes a temporary file in the same directory, syncs it and renames it over the previous file. An abandoned temporary file is never loaded automatically.
- On the development machine the first recovered checkpoint took 84.9 seconds to save (5,230,349,853 bytes). A separate process read and verified it in 27.5 seconds after initialization. The example above returned P from that table with zero evaluations. These costs favour longer runs.

## What the file preserves

After sorting rows the solver ranks the multiset of nine 7-bit columns. There are C(136,9) such multisets, fewer than 2⁴⁵. An invertible odd multiplication modulo 2⁴⁵ splits the rank into a 30-bit bucket address and a 15-bit tag. A slot holds the tag and the outcome in one atomic word. Zero is reserved for empty slots, so the all-zero encoding is skipped. Row ordering can miss symmetry reductions without conflating different games.

The format records the version, slot count, recovery flag and a bit mask per 64 slots followed by the occupied words in address order. A BLAKE3 digest covers the entire payload. Load only trusted local files. The digest checks integrity and cannot certify the original computation.

The exceptional `--recover-prefix target/edge.cache` option imports a legacy little-endian raw table prefix into a **new** checkpoint. The interrupted dump covered 9,604,956,160 bytes and had no checksum. All results derived from it retain the **PROVISIONAL** label across reloads. Use a fresh cache without this option for independent checks. The local recovered checkpoint is `.local/edge-79.cache` under this research directory.

## Cancellation test

After the release build, run `RAYON_NUM_THREADS=3 python3 research/nim21-square/checks/edge_cancel.py` on Linux. This runs the real binary with a temporary cache, interrupts the survey with SIGINT and then SIGTERM on restart, and checks for a cache hit in a third process.
