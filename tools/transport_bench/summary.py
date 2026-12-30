"""Read JSON lines from link.py. Report medians of per-run metrics, one row per arm."""
import csv
import fileinput
import json
import math
import statistics
import sys
from collections import defaultdict


def metrics(run):
    delays = sorted(run["ack_ms"])

    def percentile(p):
        return delays[math.ceil(len(delays) * p / 100) - 1]

    return dict(
        p50_ms=percentile(50),
        p95_ms=percentile(95),
        p99_ms=percentile(99),
        over_200_pct=100 * sum(d > 200 for d in delays) / len(delays),
        skipped_pct=100 * run["skipped"] / len(delays),
        chunks=run["chunks"],
        chunks_10s=run["chunks_10s"],
        terrain_ms=run["terrain_ms"],
        cpu_ms=run["cpu_ms"],
        peak_mib=run["rss_kib"] / 1024,
        ip_kb=run["wire"] / 1000,
        down_kb=run["down_wire"] / 1000,
    )


def summarize(lines):
    groups = defaultdict(dict)
    for line in lines:
        run = json.loads(line)
        group = groups[run["profile"], run["mode"]]
        if run["seed"] in group:
            raise ValueError("Repeated seed within an arm")
        group[run["seed"]] = metrics(run)
    writer = csv.writer(sys.stdout)
    for i, ((profile, mode), runs) in enumerate(sorted(groups.items())):
        fields = next(iter(runs.values())).keys()
        if i == 0:
            writer.writerow(["profile", "mode", "runs", *fields])
        writer.writerow([profile, mode, len(runs), *(
            round(statistics.median(r[key] for r in runs.values()), 2)
            for key in fields
        )])


if __name__ == "__main__":
    summarize(fileinput.input())
