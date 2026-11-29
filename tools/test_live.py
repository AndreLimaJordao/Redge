"""End-to-end validation with local Renode and a built Redge CLI."""
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[1]
CLI = Path(sys.argv[1]).resolve()
ENV = os.environ.copy()


def record(work, name, project):
    output = work / name
    subprocess.run(
        [CLI, "record", project, "1.25", output],
        cwd=work, env=ENV, check=True, timeout=120,
    )
    events = [
        json.loads(line)
        for line in (output / "events.jsonl").read_text().splitlines()
    ]
    frames = json.loads(subprocess.check_output(
        [CLI, "pcap", output / "radio.pcap"], cwd=work, timeout=30,
    ))
    coverage = json.loads((output / "events.jsonl.coverage.json").read_text())
    metrics = json.loads((output / "metrics.json").read_text())
    assert coverage["started_at"] == 0, coverage
    assert coverage["ended_at"] >= 1.25, coverage
    assert coverage["first_retained_at"] is not None, coverage
    assert coverage["renode_dropped"] == coverage["invalid_records"] == 0, coverage
    assert {event["kind"] for event in events} >= {"tx", "rx", "uart"}, events
    assert frames and all(frame["link_type"] == 195 for frame in frames), frames
    return metrics


with TemporaryDirectory() as directory:
    work = Path(directory)
    radio = record(work, "broadcast", ROOT / "examples" / "live-mesh.redge")
    assert radio["pdr"] is None, radio

    unicast = record(work, "unicast", ROOT / "examples" / "unicast.redge")
    assert unicast["matched"] >= 2 and unicast["pdr"] == 1, unicast
    assert 0 <= unicast["latency_ms"] <= 10, unicast
print("PASS: live broadcast, UART, PCAP, and instrumented unicast metrics")
