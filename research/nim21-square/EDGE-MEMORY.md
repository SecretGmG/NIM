# When is disk spill worth it?

**Try a larger RAM table within your limit first.** For a small fixed table that repeatedly evicts needed results, selective spill can beat recomputation. Once the working set fits in RAM, a disk tier has little to offer. The [bounded launcher](EDGE.md) leaves spill off by default.

## Full 6×6, 48 MiB total limit

Cold searches with one worker, a 35-second deadline and no swap. The same operating-system limit applied to every row. The table is only one part of that limit. Results include the cost of spill lookups during search.

| Table | Spill | Search time | Evaluations | Spill hits |
|---:|---|---:|---:|---:|
| 1 MiB | Off | Timed out | 7,507,973 | 0 |
| 1 MiB | Off, protect one slot per bucket | Timed out | 8,236,252 | 0 |
| 1 MiB | 64 MiB, every replacement | 24.69 s | 365,059 | 631,235 |
| 1 MiB | 64 MiB, selective | 12.73 s | 687,651 | 540,070 |
| 1 MiB | 4 MiB, every replacement | 3.11 s | 384,565 | 691,090 |
| 2 MiB | Off | 2.23 s | 388,402 | 0 |

All completed runs returned P. The selective policy writes a new result on replacement only when its expansion took at least four other evaluations. It performed more computation than spilling every replacement, but cut device reads from 546 to 251 MiB and writes from 409 to 187 MiB. The smaller 4 MiB file generated zero recorded device traffic. Linux kept the working pages in RAM. Its timing cannot predict SSD performance.

The 1 MiB table without spill did over ten times as many evaluations as the completed selective run and still hadn't finished. These counts include first visits. They measure total work, not the precise number of duplicate visits. The SSD win applies to the **same table size**. With the same total budget, using just one more MiB for the table was faster and used less memory overall.

## Control and pressure tests

- On a full 5×7, all configurations took 0.69–0.83 seconds and agreed on N. Even the 64 MiB sparse file produced zero recorded device traffic. Small differences at this scale need repeated trials.
- On a 5×9 with two cells in its first row, the total limit was 12 MiB. With 4 MiB in the table and a 16 MiB selective spill file, the search timed out after 90 seconds despite 658,524 spill hits. Without spill the same table finished in 71.46 seconds after 11,986,538 evaluations. An 8 MiB RAM table finished in 10.29 seconds after 1,485,767 evaluations. Both returned P. The spill run read about 1.91 GiB from the device. A file hit can require an entire page read to retrieve a single eight-byte result.

## Reproduction and scope

Run from the repository root on Linux with systemd user scopes and the cgroup v2 memory and I/O controllers.

```sh
cargo build -p nim21-square --release --locked --bin edge -j 2
python3 research/nim21-square/checks/edge_memory.py
python3 research/nim21-square/checks/edge_memory.py --tight
```

[6×6 and 5×7 measurements](results/edge-memory.csv) · [5×9 measurements](results/edge-tight.csv) · [Benchmark script](checks/edge_memory.py)

Each row is a single release-mode run on the development laptop with a fresh table and disposable spill file. Checkpoints were disabled. Time covers search only. The script verifies memory and swap limits and records cgroup peak memory and device counters at process exit. Counters can exclude delayed writeback. Device traffic depends on the filesystem, page cache and other load. A timeout reports work to the deadline and gives no final outcome or completion estimate.

These intentionally small budgets make repeated eviction visible in short tests. They do not establish a speedup at GiB scale, with multiple workers, or on a full 7×9. The fixed-size solver still accepts at most seven rows and nine columns. Larger board representations and the general nimber evaluator have separate resource requirements.
