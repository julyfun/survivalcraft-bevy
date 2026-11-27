"""Validate production height-fog GPU material against original parameters."""
import json
import math
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
data = json.loads((ROOT / "validation/air-fog-native-report.json").read_text())


def linear(rgb):
    return np.where(rgb <= .04045, rgb / 12.92, ((rgb + .055) / 1.055) ** 2.4)


def srgb(rgb):
    rgb = np.clip(rgb, 0, 1)
    return np.where(rgb <= .0031308, rgb * 12.92, 1.055 * rgb ** (1 / 2.4) - .055)


def integral(y, fog):
    t = np.clip((y - fog["bottom"]) / (fog["top"] - fog["bottom"]), 0, 1)
    return t * t * (3 - 2 * t) * (fog["top"] - fog["bottom"]) + fog["bottom"]


checks = {}
total = 0
for case in data["cases"]:
    image = np.asarray(Image.open(ROOT / f"validation/air-fog-native-{case['name']}.png").convert("RGBA"), dtype=np.int16)
    assert image.shape == (720, 1180, 4)
    fog = case["fog"]
    eye = np.array(case["input"]["eye"], dtype=np.float64)
    color = linear(np.array(fog["color"][:3]) / 255)
    errors = []
    factors = []
    for point in data["points"]:
        x, y = point["pixel"]
        dx, dy = np.meshgrid(np.arange(-3, 4), np.arange(-3, 4))
        step = 2 * math.tan(math.radians(75) / 2) * point["distance"] / 720
        pos = np.array(point["relative"])
        px = pos[0] + dx * step
        py = pos[1] - dy * step
        distance = np.sqrt(px**2 + (py * fog["vertical"])**2 + pos[2]**2)
        t = np.clip((eye[1] - fog["bottom"]) / (fog["top"] - fog["bottom"]), 0, 1)
        # Integrate the smoothstep layer along each actual pixel ray.
        average = np.divide(integral(eye[1] + py, fog) - integral(eye[1], fog), py,
                            out=np.full_like(py, 6 * t * (1 - t)), where=abs(py) > .00001)
        factor = np.clip(np.clip(fog["density"] * (distance - fog["start"]), 0, 1)
                         + average * fog["fog_density"] * distance, 0, 1)
        expected = np.ones((7, 7, 3))
        if point["fog_enabled"]:
            expected += (color - 1) * factor[..., None]
            factors.extend(factor.flat)
        expected = np.rint(srgb(expected) * 255).astype(np.int16)
        errors.append(abs(image[y-3:y+4, x-3:x+4, :3] - expected))
    errors = np.concatenate([e.reshape(-1, 3) for e in errors])
    total += errors.shape[0]
    checks[case["name"]] = {"checked_pixels": int(errors.shape[0]), "max_rgb_error": int(errors.max()),
                            "pixels_over_two": int((errors.max(axis=1) > 2).sum()),
                            "opaque": bool((image[..., 3] == 255).all()),
                            "minimum_fog": float(min(factors)), "maximum_fog": float(max(factors))}
result = {"native_gpu_capture": data["native_gpu_capture"], "checked_pixels": total, "cases": checks,
          "scope": "Actual production terrain material, eleven original parameter sets, 3D height/distance rays and unfogged controls. Enhanced Bevy linear-color blending; not original device pixels."}
(ROOT / "validation/air-fog-native-checks.json").write_text(json.dumps(result, indent=2) + "\n")
print(json.dumps(result, indent=2))
assert data["native_gpu_capture"]
assert len(checks) == 11
assert all(c["pixels_over_two"] == 0 and c["opaque"] for c in checks.values())
