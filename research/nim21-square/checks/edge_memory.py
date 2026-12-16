"""Run cold, single-worker edge searches under Linux cgroup v2. See EDGE.md."""
import csv
from pathlib import Path
import re
import subprocess
import sys

root = Path(__file__).resolve().parents[3]
binary = root / "target/release/edge"
runner = r"""
set -eu
group=/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup)
test "$(cat "$group/memory.max")" = "$1"
shift
test "$(cat "$group/memory.swap.max")" = 0
status=0
"$@" 2>&1 || status=$?
echo "status $status"
echo "peak $(cat "$group/memory.peak")"
cat "$group/io.stat"
"""

def bench(board, mib, policy, spill, threshold, limit=48):
    args = [str(binary), "--no-cache", "--board", board, "--cache-mib", str(mib),
            "--policy", policy, "--cost", str(threshold), "--seconds", "90" if limit == 12 else "35"]
    if spill:
        args += ["--spill-mib", str(spill)]
    out = subprocess.check_output([
        "systemd-run", "--user", "--scope", "-q", "-p", f"MemoryMax={limit}M",
        "-p", "MemorySwapMax=0", "-p", "CPUQuota=110%", "env", "RAYON_NUM_THREADS=1",
        "sh", "-c", runner, "bench", str(limit << 20), *args], text=True, timeout=115)
    if "disabling spill" in out:
        raise RuntimeError(out)
    if "status 0" in out:
        outcome = re.search(r'\] ([PN])', out)[1]
        assert outcome == ("P" if board.startswith(("63,", "3,")) else "N"), out
    elif "search stopped before completion" in out:
        outcome = "timeout"
    else:
        raise RuntimeError(out)
    elapsed, nodes, evictions = re.findall(r'([\d.]+)s (\d+) evaluations (\d+) evictions', out)[-1]
    spill_counts = re.search(r'spill (\d+) reads (\d+) writes (\d+) hits', out)
    io = [sum(map(int, re.findall(key + r'=(\d+)', out))) for key in ("rbytes", "wbytes")]
    return [board, mib, policy, spill, threshold, outcome, elapsed, nodes, evictions,
            *(spill_counts.groups() if spill_counts else [0]*3), re.search(r'peak (\d+)', out)[1], *io]

if __name__ == "__main__":
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow("board table_MiB policy spill_MiB min_cost result seconds evaluations evictions reads writes hits peak_bytes device_read_bytes device_write_bytes".split())
    if "--tight" in sys.argv:
        for table, spill in [(4,16), (4,0), (8,0)]:
            writer.writerow(bench("3,511,511,511,511", table, "replace", spill, 4, limit=12))
            sys.stdout.flush()
        sys.exit(0)
    for board in ["63,63,63,63,63,63", "127,127,127,127,127"]:
        for table, policy, spill, cost in [(1,"replace",64,0), (1,"replace",64,4),
                                           (1,"replace",4,0), (2,"replace",0,0),
                                           (1,"replace",0,0), (1,"protect",0,4)]:
            writer.writerow(bench(board, table, policy, spill, cost))
            sys.stdout.flush()
