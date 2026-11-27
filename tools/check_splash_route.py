"""Validate the production input route, camera depths, captures and fade timing."""
import json
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
data = json.loads((ROOT / "validation/splash-route-report.json").read_text())
dry, wet, out, faded = data["cases"]
checks = {
    "ordinary_input_without_uniform_injection": data["native_gpu_capture"] and not data["render_uniform_injection"],
    "initially_dry_no_crossing": dry["name"] == "dry" and dry["depths"]["water"] <= 0 and not dry["underwater"] and dry["frame"] is None and dry["cross_time"] is None,
    "walk_and_look_down_dive_enters": wet["name"] == "underwater" and wet["depths"]["water"] > 0 and wet["underwater"] and wet["frame"] is not None and wet["frame"]["factor"] > .01,
    "swim_jump_crosses_out_with_new_effect": out["name"] == "exited" and out["depths"]["water"] <= 0 and not out["underwater"] and out["frame"] is not None and out["cross_time"] > wet["cross_time"],
    "returns_to_platform_and_fades": faded["name"] == "faded" and faded["eye"][0] < -3.2 and faded["depths"]["water"] <= 0 and faded["frame"] is None and faded["time"] > out["cross_time"] + 1.3,
    "monotonic_game_time": all(a["time"] < b["time"] for a, b in zip(data["cases"], data["cases"][1:])),
}
for case in data["cases"]:
    image = np.asarray(Image.open(ROOT / f"validation/splash-route-{case['name']}.png").convert("RGBA"))
    checks[f"{case['name']}_visible_world_capture"] = image.shape == (720, 1180, 4) and bool((image[..., 3] == 255).all()) and len(np.unique(image[..., :3].reshape(-1, 3), axis=0)) > 100
result = {"checks": checks, "scope": "Actual production client intent route and native world captures, not original full-scene pixel parity."}
(ROOT / "validation/splash-route-checks.json").write_text(json.dumps(result, indent=2))
print(json.dumps(result, indent=2))
assert all(checks.values())
