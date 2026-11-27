"""Independent source-shader rules on actual production Bevy material captures."""
import json
import math
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
data = json.loads((ROOT / "validation/world-fog-native-report.json").read_text())
reference = json.loads((ROOT / "tests/fixtures/worldfog24/reference.json").read_text())
contracts = {c["name"]: c for c in reference["contracts"]}
assert contracts["AlphaTested"]["vertex_alpha_fog"]
assert not contracts["AlphaTested"]["fragment_alpha_fog"]
assert contracts["AlphaTested"]["zero_alpha_discard"]
assert contracts["Model"]["fragment_alpha_fog"]
assert contracts["Highlight"]["fragment_alpha_fog"]


def linear(rgb):
    rgb = np.asarray(rgb, dtype=float) / 255
    return np.where(rgb <= .04045, rgb / 12.92, ((rgb + .055) / 1.055) ** 2.4)


def srgb(rgb):
    rgb = np.clip(rgb, 0, 1)
    return np.where(rgb <= .0031308, rgb * 12.92, 1.055 * rgb ** (1 / 2.4) - .055)


def integral(y, f):
    t = np.clip((y - f["bottom"]) / (f["top"] - f["bottom"]), 0, 1)
    return t*t*(3 - 2*t)*(f["top"] - f["bottom"]) + f["bottom"]


checks = []
background = linear([23, 31, 47])
color = linear([128, 96, 64]) * [.4, .6, .8]
for case in data["cases"]:
    image = np.asarray(Image.open(ROOT / f"validation/world-fog-native-{case['phase']}.png").convert("RGBA"), dtype=np.int16)
    assert image.shape == (720, 1180, 4) and (image[..., 3] == 255).all()
    fog = case["fog"]
    for point in data["points"]:
        x, y = point["pixel"]
        col = point["column"]
        dx, dy = np.meshgrid(np.arange(-3, 4), np.arange(-3, 4))
        step = 2 * math.tan(math.radians(75)/2) * 20 / 720
        px = (x + .5 + dx - 590) * step
        py = (360 - y - .5 - dy) * step
        distance = np.sqrt(px*px + (py*fog["vertical"])**2 + 20**2)
        ey = case["eye"][1]
        average = (integral(ey + py, fog) - integral(ey, fog)) / py
        factor = np.clip(np.clip(fog["density"]*(distance-fog["start"]), 0, 1) + average*fog["fog_density"]*distance, 0, 1)
        vertex_alpha = 1 if col == 5 else .5
        alpha = .8 * vertex_alpha * point["texture_alpha"] / 255
        expected = np.broadcast_to(color, (7, 7, 3)).copy()
        if col in (0, 1, 2, 5, 6):
            opacity = alpha if col in (1, 6) else .8*vertex_alpha
            expected += (linear(fog["color"][:3])*opacity - expected)*factor[..., None]
        discarded = (col in (2, 3, 4, 6, 7) and alpha == 0) or (col == 5 and alpha <= .5)
        if discarded:
            expected[:] = background
        elif col == 5:
            expected = expected*alpha + background*(1-alpha)
        else:
            expected += background*(1-alpha)
        expected = np.rint(srgb(expected)*255).astype(np.int16)
        errors = abs(image[y-3:y+4, x-3:x+4, :3] - expected)
        checks.append({"phase":case["phase"], "family":data["families"][col], "texture_alpha":point["texture_alpha"], "pixels":49, "max_rgb_error":int(errors.max()), "pixels_over_two":int((errors.max(axis=2)>2).sum())})
result = {"native_gpu_capture":True, "render_uniform_injection":True, "checked_pixels":sum(c["pixels"] for c in checks), "max_rgb_error":max(c["max_rgb_error"] for c in checks), "checks":checks, "scope":"Eight actual production material variants, four texture alpha values, two original air parameter sets and one controlled liquid set. Independent original vertex-alpha / fragment-alpha fog, cutout and premultiplied / nonpremultiplied equations, pixel-ray integration and Bevy linear-color adaptation. Not original GPU pixels or multiplayer proof."}
(ROOT / "validation/world-fog-native-checks.json").write_text(json.dumps(result, indent=2)+"\n")
print(json.dumps({k:v for k,v in result.items() if k != "checks"}, indent=2))
bad = [c for c in checks if c["pixels_over_two"]]
assert not bad, bad
