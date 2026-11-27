"""Validate original snapshot provenance; optionally compare reverse-order exports."""
import argparse
import gzip
import hashlib
import json
import struct
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def check(directory):
    manifest = json.loads((directory / "manifest.json").read_text(encoding="utf-8-sig"))
    assert (manifest["format"], manifest["version"]) == ("T24P/1", "2.4.40.8")
    hashes = {}
    identities = set()
    for case in manifest["cases"]:
        raw = gzip.decompress((directory / case["file"]).read_bytes())
        assert len(raw) == 20 + 65536 * 4 + 512, case["file"]
        magic, seed, x, z, stage = struct.unpack_from("<4siiiI", raw)
        assert (magic, seed, [x, z], stage) == (b"T24P", case["seed"], case["chunk"], case["pass"])
        identity = seed, x, z, stage
        assert identity not in identities, f"Duplicate case {identity}"
        identities.add(identity)
        digest = hashlib.sha256(raw).hexdigest()
        assert digest == case["sha256"], case["file"]
        hashes[identity] = digest
    for name in ["terrain-brushes24.bin", "tree-brushes24.bin"]:
        kernels = gzip.decompress((ROOT / f"src/data/{name}.gz").read_bytes())
        assert kernels[:4] == b"T24B"
        assert hashlib.sha256(kernels).hexdigest() == manifest["assemblies"][name]
    metadata = (ROOT / "src/data/generation-blocks24.bin").read_bytes()
    assert len(metadata) == 1024
    assert hashlib.sha256(metadata).hexdigest() == manifest["assemblies"]["generation-blocks24.bin"]
    print(f"Verified {len(hashes)} original snapshot SHA256 values, both brush tables, and block metadata.")
    return hashes


def coverage(directory, destination):
    """Count observed original pass-4 blocks, rather than RNG eligibility alone."""
    manifest = json.loads((directory / "manifest.json").read_text(encoding="utf-8-sig"))
    totals = Counter()
    cases = []
    tracked = {9, 10, 11, 255, 262, 12, 13, 14, 225, 256, 263, 127, 131,
               244, 87, 86, 189, 190, 197, 258, 226, 229, 232, 233, 61, 62,
               51, 52, 217, 136, 96, 95, 31, 132}
    for case in manifest["cases"]:
        if case["pass"] != 4:
            continue
        raw = gzip.decompress((directory / case["file"]).read_bytes())
        counts = Counter(v & 1023 for (v,) in struct.iter_unpack("<I", raw[20:262164]))
        observed = {str(i): counts[i] for i in sorted(tracked) if counts[i]}
        totals.update({int(i): n for i, n in observed.items()})
        cases.append({"seed": case["seed"], "chunk": case["chunk"], "counts": observed})
    report = {
        "source": "Original 2.4.40.8 pass-4 snapshots; before runtime updates",
        "snapshot_count": len(manifest["cases"]),
        "final_chunk_count": len(cases),
        "total_cells_by_contents": {str(i): totals[i] for i in sorted(tracked)},
        "unobserved_tracked_contents": sorted(tracked - totals.keys()),
        "cases": cases,
    }
    destination.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(f"Wrote observed feature coverage for {len(cases)} original final chunks to {destination}.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", nargs="?", type=Path, default=ROOT / "tests/fixtures/terrain24")
    parser.add_argument("--compare-other", type=Path)
    parser.add_argument("--coverage", type=Path, help="Write original final-chunk feature census JSON")
    args = parser.parse_args()
    baseline = check(args.directory)
    if args.compare_other:
        assert baseline == check(args.compare_other), "Export order changed reference output"
        print("Forward/reverse exports are identical for every seed, chunk and pass.")
    if args.coverage:
        coverage(args.directory, args.coverage)
