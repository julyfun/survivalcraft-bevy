"""Check real Bevy 3D fog on white geometry against original liquid parameters."""
import json
import math
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
data = json.loads((ROOT / "validation/liquid-fog-native-report.json").read_text())


def linear(rgb):
    return np.where(rgb <= .04045, rgb / 12.92, ((rgb + .055) / 1.055) ** 2.4)


def srgb(rgb):
    rgb = np.clip(rgb, 0, 1)
    return np.where(rgb <= .0031308, 12.92 * rgb, 1.055 * rgb ** (1 / 2.4) - .055)


checks = {}
for case in data["cases"]:
    image = np.asarray(Image.open(ROOT / f"validation/liquid-fog-native-{case['name']}.png").convert("RGBA"), dtype=np.int16)
    assert image.shape == (720, 1180, 4)
    fog = case["fog"]
    color = np.array(fog["color"][:3] if fog else [23, 31, 47], dtype=np.float64)
    background = abs(image[10, 10, :3] - color)
    errors = []
    for point in data["points"]:
        x, y = point["pixel"]
        dx, dy = np.meshgrid(np.arange(-3, 4), np.arange(-3, 4))
        expected = np.ones((7, 7, 3))
        if fog and point["fog_enabled"]:
            center = np.array(point["position"])
            step = 2 * math.tan(math.radians(75) / 2) * point["z_distance"] / 720
            distance = np.sqrt((center[0] + dx * step)**2 + (center[1] - dy * step)**2 + center[2]**2)
            alpha = np.clip(fog["density"] * (distance - fog["start"]), 0, 1)
            expected = 1 + (linear(color / 255) - 1) * alpha[..., None]
        expected = np.rint(srgb(expected) * 255).astype(np.int16)
        actual = image[y-3:y+4, x-3:x+4, :3]
        errors.append(abs(actual - expected))
    errors = np.concatenate([x.reshape(-1, 3) for x in errors])
    checks[case["name"]] = {"rgb_samples": int(errors.shape[0]), "maximum_rgb_error": int(errors.max()), "pixels_over_two_byte_tolerance": int((errors.max(axis=1) > 2).sum()), "background_rgb_error": int(background.max()), "opaque_output": bool((image[..., 3] == 255).all())}
checks["air_restored_identical"] = (ROOT / "validation/liquid-fog-native-clear.png").read_bytes() == (ROOT / "validation/liquid-fog-native-restored.png").read_bytes()
result = {"scope": "Actual Bevy 3D DistanceFog with original liquid parameters; 7x7 center samples on each of 18 quads. Linear framebuffer comparison, not original GPU or whole-game parity.", "checks": checks}
(ROOT / "validation/liquid-fog-native-pixels.json").write_text(json.dumps(result, indent=2))
print(json.dumps(result, indent=2))
assert all(c["pixels_over_two_byte_tolerance"] == 0 and c["background_rgb_error"] <= 1 and c["opaque_output"] for c in checks.values() if isinstance(c, dict))
assert checks["air_restored_identical"]
