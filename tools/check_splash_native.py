"""Independent original UV/color pixel comparison in Bevy linear additive space."""
import hashlib
import json
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
source_path = ROOT / "tests/fixtures/splash24/reference.json"
source = json.loads(source_path.read_text())
report = json.loads((ROOT / "validation/splash-native-report.json").read_text())
texture = np.asarray(Image.open(ROOT / "assets/imported/Textures/SplashOverlay.png").convert("RGBA"), dtype=np.float64) / 255


def linear(rgb):
    return np.where(rgb <= .04045, rgb / 12.92, ((rgb + .055) / 1.055) ** 2.4)


def srgb(rgb):
    rgb = np.clip(rgb, 0, 1)
    return np.where(rgb <= .0031308, 12.92 * rgb, 1.055 * rgb ** (1 / 2.4) - .055)


checks = {}
for case in report["cases"]:
    frame = next(c for c in source["cases"] if c["name"] == case["source_case"])["frames"][case["source_frame"]]
    actual = np.asarray(Image.open(ROOT / f"validation/splash-native-{case['name']}.png").convert("RGBA"), dtype=np.int16)
    w, h = case["size"]
    assert actual.shape == (h, w, 4)
    expected = np.full((h, w, 3), linear(128 / 255))
    if frame["vertices"]:
        original = frame["vertices"][0]
        offset = original["uv"]
        tint = np.array(original["color"], dtype=np.float64) / 255
        x, y = np.meshgrid((np.arange(w) + .5) / h, (np.arange(h) + .5) / h)
        tx = np.floor(((x + offset[0]) % 1) * texture.shape[1]).astype(int)
        ty = np.floor(((y + offset[1]) % 1) * texture.shape[0]).astype(int)
        sample = texture[ty, tx]
        expected += linear(sample[..., :3] * tint[:3]) * sample[..., 3:4] * tint[3]
    expected = np.rint(srgb(expected) * 255).astype(np.int16)
    diff = abs(actual[..., :3] - expected)
    checks[case["name"]] = {"size": [w, h], "maximum_rgb_error": int(diff.max()), "pixels_over_two_byte_tolerance": int((diff.max(axis=2) > 2).sum()), "mean_rgb_error": float(diff.mean()), "opaque_output": bool((actual[..., 3] == 255).all())}
checks["resize_restore_identical"] = (ROOT / "validation/splash-native-enter.png").read_bytes() == (ROOT / "validation/splash-native-restored.png").read_bytes()
result = {"scope": "Actual original queued UV/byte tint and imported texture, independently composed in Bevy linear SourceAlpha/One additive space. Not original GPU or full-scene parity.", "fixture_sha256": hashlib.sha256(source_path.read_bytes()).hexdigest(), "checks": checks}
(ROOT / "validation/splash-native-pixels.json").write_text(json.dumps(result, indent=2))
print(json.dumps(result, indent=2))
assert all(c["pixels_over_two_byte_tolerance"] == 0 and c["opaque_output"] for c in checks.values() if isinstance(c, dict))
assert checks["resize_restore_identical"]
