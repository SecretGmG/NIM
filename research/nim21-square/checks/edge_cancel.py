"""Linux smoke test. Build edge in release mode first. Uses a 1 MiB cache."""

from pathlib import Path
import signal
import subprocess
import tempfile

binary = Path(__file__).resolve().parents[3] / "target/release/edge"
with tempfile.TemporaryDirectory() as folder:
    cache = Path(folder) / "test.cache"
    command = [binary, "--cache-mib", "1", "--cache", cache, "--seconds", "60"]
    for sig in (signal.SIGINT, signal.SIGTERM):
        with subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                              text=True) as proc:
            try:
                for line in proc.stdout:
                    print(line, end="", flush=True)
                    if "start 5x7 axis=0 left=1" in line:
                        proc.send_signal(sig)
                        break
                else:
                    raise AssertionError("survey failed before cancellation")
                output, _ = proc.communicate(timeout=300)
                print(output, flush=True)
                assert proc.returncode == 1 and "checkpoint ready" in output
            finally:
                if proc.poll() is None:
                    proc.kill()
    result = subprocess.run(command + ["--board", "0,127,127,127,127"],
                            text=True, capture_output=True, check=True, timeout=300)
    print(result.stdout, result.stderr)
    assert "verified" in result.stderr and "0 evaluations" in result.stderr
    assert result.stdout.strip().endswith(" N")
