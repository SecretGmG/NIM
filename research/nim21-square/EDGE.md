# Saving and resuming the 7×9 search

The `edge` binary solves normal-play outcomes for boards fitting in **seven rows and nine columns**. A P result means the player to move loses. N means they win. A rectangle can be transposed to fit. This solver cannot handle the full 9×9.

## Run with a hard memory limit

On Linux with systemd user scopes and cgroup v2, use [edge-limited](edge-limited). The default limit is **576 MiB for the whole job**, including filesystem cache, with swap disabled. The launcher checks both limits inside the scope and refuses to run if it cannot enforce them. The table defaults to the budget minus 64 MiB, leaving space for worker stacks, temporary moves, checkpoint buffers and file pages. A memory limit bounds resource use, not execution time. A job that exceeds the kernel limit can be killed, losing changes since its last checkpoint.

From the repository root, try a 5×9 with two cells left in the first row. Each number is a decimal row mask with a bit set for each live cell. Omitted rows are empty.

```sh
cargo build --release --locked -p nim21-square --bin edge -j 2
research/nim21-square/edge-limited --ram-mib 128 --seconds 120 --board 3,511,511,511,511
```

This example allocates a 64 MiB table. Set `--cache-mib` to use a smaller table under the same limit. The launcher accepts 65 through 12,352 MiB. The standalone binary `target/release/edge` defaults to a fixed 512 MiB table and at most four Rayon workers. It has no whole-job cgroup limit by itself. The table accepts 1 through 12,288 MiB. Neither the table nor the spill file grows with search length. These controls apply to the research solver only.

**Press Ctrl-C once and wait for `checkpoint ready` before closing the process.** The default file is `research/nim21-square/.local/clean-<table MiB>.cache` in the source checkout used to build the binary. Its directory is created automatically. Use `--cache PATH` to select another file or `--no-cache` to disable checkpointing. A checkpoint requires the same table size on reload. The original 12 GiB format keeps the name `clean.cache`. Use `--cache-mib 12288` and a sufficient job limit to reuse existing 12 GiB checkpoints. A smaller limit never triggers automatic expansion to load a file.

Run the same command again to reuse completed positions. The solver restarts the query, so a previously solved root still in the cache needs zero new evaluations. A search interrupted within a branch revisits its unfinished ancestors. Evicted positions may need fresh work. Omit `--board` to survey openings on a series of rectangles, stopping each orientation at the first P result. [Partial survey](results/edge-partial.txt) records the earlier run before recovery. No conclusion follows for unlisted openings.

## Experimental disk spill

Start with RAM alone. [Measured recomputation and disk costs](EDGE-MEMORY.md) explain when spill can help. To try a bounded second level with a 64 MiB RAM table and 256 MiB scratch file, run

```sh
research/nim21-square/edge-limited --ram-mib 128 --spill-mib 256 --cost 4 --board 3,511,511,511,511
```

- Spill is off by default. A full RAM bucket miss probes a 64 KiB bit filter, followed by an exact key check in a direct-mapped scratch file if the filter permits. A collision can lose a hit. It cannot return another key's result.
- During replacement the solver copies a newly solved position to disk if at least `--cost` additional evaluations occurred during its expansion. The default is four. Zero copies every result inserted into a full bucket. With several workers the count includes concurrent work. It affects retention only.
- The file is created in `.local` and immediately unlinked on Linux. Its logical size is fixed at 1 to 65,536 MiB, and the OS reclaims it at exit. Spill I/O errors during search disable the tier. Only the RAM table is checkpointed. Disk hits can be expensive, especially across workers sharing the file lock.
- The optional RAM policy `--policy protect` reserves the last slot of each full bucket for costly results. The default `--policy replace` rotates through all slots.

## Costs and interruption

- A checkpoint uses eight mask bytes per 64 slots, one word per occupied slot and 49 bytes of metadata. Reserve room for two copies during a save, plus any spill file. Two full checkpoints of the default table take about 1,056 MiB together. The optional raw import needs separate space.
- By default the solver saves about every 15 minutes during search and saves changes on normal exit, Ctrl-C, SIGTERM, SIGHUP or a time limit. A stopped search exits unsuccessfully even if the save succeeded. Wait for the `saved` message. The time limit excludes initialization, loading and the final write. A periodic write can delay handling the limit.
- A forced kill can lose work since the last completed save. A lock prevents two writers sharing the same checkpoint. The solver writes a temporary file in the same directory, syncs it and renames it over the previous file. An abandoned temporary file is never loaded automatically.
- On the development machine the first recovered checkpoint took 84.9 seconds to save (5,230,349,853 bytes). A separate process read and verified it in 27.5 seconds after initialization. The example above returned P from that table with zero evaluations. These costs favour longer runs.

## What the file preserves

After sorting rows the solver ranks the multiset of nine 7-bit columns. There are C(136,9) such multisets, fewer than 2⁴⁵. An odd multiplication modulo 2⁴⁵ permutes the ranks. The legacy 12 GiB format uses the top 30 bits for a six-way bucket and the other 15 bits for a tag in a 16-bit word. Smaller tables mix the high bits into the low bits with an invertible XOR shift, then divide by the number of four-way buckets. The remainder identifies the bucket and the quotient fits into 29 bits even at 1 MiB. These tables use 32-bit words. A slot holds the tag and the outcome in one atomic word. Zero is reserved for empty slots, so the all-zero encoding is skipped. Row ordering can miss symmetry reductions without conflating different games.

The format records the version, slot count, recovery flag and a bit mask per 64 slots followed by the occupied words in address order. A BLAKE3 digest covers the entire payload. Load only trusted local files. The digest checks integrity and cannot certify the original computation.

The exceptional `--cache-mib 12288 --recover-prefix target/edge.cache` option imports a legacy little-endian raw table prefix into a **new** checkpoint. Omit `--recover-prefix` on all later runs. The interrupted dump covered 9,604,956,160 bytes and had no checksum. All results derived from it retain the **PROVISIONAL** label across reloads. Use a fresh cache without this option for independent checks. The local recovered checkpoint is `.local/edge-79.cache` under this research directory.

## Cancellation test

After the release build, run `RAYON_NUM_THREADS=3 python3 research/nim21-square/checks/edge_cancel.py` on Linux. This runs the real binary with a temporary cache, interrupts the survey with SIGINT and then SIGTERM on restart, and checks for a cache hit in a third process.
