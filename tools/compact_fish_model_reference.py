"""Select original two-frame checkpoint windows; keep the full oracle locally."""
import argparse
import copy
import hashlib
import json
from pathlib import Path

p = argparse.ArgumentParser(description=__doc__)
p.add_argument("source", type=Path)
p.add_argument("output", type=Path)
a = p.parse_args()
assert not a.output.exists(), "Keep the recorded fixture immutable"
raw = a.source.read_bytes()
source = json.loads(raw)
assert source["format"] == "FISHMODEL24/1" and len(source["traces"]) == 32
starts = {"swim": 60, "turn-bend": 60, "dig": 60, "attack-release": 70,
          "feed-attack": 19, "ice-death": 29, "wrap-variable": 1, "body-rotation": 89}
small = {k: copy.deepcopy(source[k]) for k in ("format", "assemblies", "profiles", "models")}
small["scope"] = "Original two-frame windows with original state and bone-override checkpoints; the full 3840-frame oracle remains local. No runtime state is derived from these fixtures."
small["full_source_sha256"] = hashlib.sha256(raw).hexdigest()
small["traces"] = []
for trace in source["traces"]:
    scenario = trace["name"].removeprefix(trace["template"] + "-")
    start = starts[scenario]
    frames = copy.deepcopy(trace["frames"][start - 1:start + 1])
    assert len(frames) == 2
    initial = trace["initial"] if start == 1 else trace["frames"][start - 2]["state"]
    initial = {k: v for k, v in initial.items() if k not in ("absolute", "eye")}
    small["traces"].append(dict(name=f"{trace['name']}-ticks-{start}-{start+1}",
                                template=trace["template"], initial=initial, frames=frames))
a.output.parent.mkdir(parents=True, exist_ok=True)
a.output.write_text(json.dumps(small, separators=(",", ":")) + "\n", encoding="utf8")
print(json.dumps(dict(traces=len(small["traces"]), frames=64, bytes=a.output.stat().st_size,
                     full_source_sha256=small["full_source_sha256"])))
