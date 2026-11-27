"""Validate real dive/fog/sky restoration and actual camera fog parameters."""
import json
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
data = json.loads((ROOT / "validation/liquid-fog-route-report.json").read_text())
dry, shallow, deep, exited, faded = data["cases"]
checks = {
    "ordinary_input_no_uniform_injection": data["native_gpu_capture"] and not data["render_uniform_injection"],
    "captures_expected_stages": [c["name"] for c in data["cases"]] == ["dry", "shallow", "deep", "exited", "faded"],
    "dry_has_air_and_visible_sky": dry["fog"] is None and dry["visible_sky"] > 0,
    "shallow_enters_original_liquid_fog": shallow["depths"]["water"] > 0 and shallow["fog"]["kind"] == "water" and shallow["visible_sky"] == 0,
    "deep_dive_over_eight_meters": deep["depths"]["water"] >= 8 and deep["visible_sky"] == 0,
    "deeper_water_is_denser_and_darker": deep["fog"]["density"] > shallow["fog"]["density"] and deep["fog"]["color"][1] < shallow["fog"]["color"][1],
    "swim_jump_restores_air_and_sky": exited["fog"] is None and exited["visible_sky"] == dry["visible_sky"] and exited["frame"] is not None,
    "platform_and_fade_restored": faded["fog"] is None and faded["visible_sky"] == dry["visible_sky"] and faded["eye"][0] < -3.2 and faded["frame"] is None,
}
for case in data["cases"]:
    image = np.asarray(Image.open(ROOT / f"validation/liquid-fog-route-{case['name']}.png").convert("RGBA"))
    checks[f"{case['name']}_opaque_native_world"] = image.shape == (720,1180,4) and bool((image[...,3] == 255).all())
    if case["fog"]:
        f = case["fog"]
        checks[f"{case['name']}_actual_camera_matches_parameters"] = bool(np.allclose(case["applied_falloff"], [f["start"],f["start"]+1/f["density"]], rtol=1e-6, atol=1e-6) and np.allclose(case["applied_color"],np.array(f["color"])/255,atol=1e-7,rtol=0))
    else:
        f = case["air_fog"]
        checks[f"{case['name']}_actual_air_falloff_restored"] = bool(np.allclose(case["applied_falloff"], [f["start"], f["start"] + 1/f["density"]], rtol=1e-6))
    checks[f"{case['name']}_terrain_height_fog_switches_with_liquid"] = case["height_fog_enabled"] == (case["fog"] is None) and case["terrain_fog_materials"] > 0
deep_image = np.asarray(Image.open(ROOT / "validation/liquid-fog-route-deep.png").convert("RGB"),dtype=np.int16)
sky_error = abs(deep_image[40:160,500:680] - np.array(deep["fog"]["color"][:3])).max()
checks["deep_upward_view_has_fog_background"] = bool(sky_error <= 1)
result = {"checks":checks,"deep_sky_roi_max_rgb_error":int(sky_error),"scope":"Actual production inputs and camera fog/sky state with native 8m dive captures; no original full-scene GPU claim."}
(ROOT / "validation/liquid-fog-route-checks.json").write_text(json.dumps(result,indent=2))
print(json.dumps(result,indent=2))
assert all(checks.values())
