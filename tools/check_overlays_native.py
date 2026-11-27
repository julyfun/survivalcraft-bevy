"""Compare native GPU pixels to independently rasterized original queued geometry.

Color compositing uses Bevy's linear framebuffer; this does not assert original
Direct3D gamma-space blending or original full-scene GPU parity.
"""
import json
import hashlib
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
reference = json.loads((ROOT / "tests/fixtures/overlays24/reference.json").read_text())
report = json.loads((ROOT / "validation/overlays-native-report.json").read_text())
texture = np.asarray(Image.open(ROOT / "assets/imported/Textures/IceOverlay.png").convert("RGBA"), dtype=np.float64) / 255


def linear(rgb):
    return np.where(rgb <= .04045, rgb / 12.92, ((rgb + .055) / 1.055) ** 2.4)


def srgb(rgb):
    rgb = np.clip(rgb, 0, 1)
    return np.where(rgb <= .0031308, 12.92 * rgb, 1.055 * rgb ** (1 / 2.4) - .055)


def coverage(size, factor):
    w, h = size
    case = next(c for c in reference["ice"] if c["size"] == size and c["factor"] == factor)
    vertices = np.array([v["p"] for v in case["vertices"]])
    mask = np.zeros((h, w), dtype=bool)
    for triangle in vertices.reshape((-1, 3, 3)):
        p = (triangle[:, :2] / .4 + .5) * [w, h]
        p[:, 1] = h - p[:, 1]
        lo = np.maximum(np.floor(p.min(axis=0)).astype(int), 0)
        hi = np.minimum(np.ceil(p.max(axis=0)).astype(int), [w, h])
        xx, yy = np.meshgrid(np.arange(lo[0], hi[0]) + .5, np.arange(lo[1], hi[1]) + .5)
        edges = []
        for i in range(3):
            a, b = p[i], p[(i + 1) % 3]
            edges.append((b[0] - a[0]) * (yy - a[1]) - (b[1] - a[1]) * (xx - a[0]))
        inside = np.logical_and.reduce([e >= 0 for e in edges]) | np.logical_and.reduce([e <= 0 for e in edges])
        mask[lo[1]:hi[1], lo[0]:hi[0]] |= inside
    return mask


checks = {}
for case in report["cases"]:
    actual = np.asarray(Image.open(ROOT / f"validation/overlays-native-{case['name']}.png").convert("RGB"), dtype=np.int16)
    w, h = case["size"]
    assert actual.shape == (h, w, 3)
    x, y = np.meshgrid((np.arange(w) + .5) / w, (np.arange(h) + .5) / h)
    expected = np.full((h, w, 3), linear(128 / 255))
    mask = np.zeros((h, w), dtype=bool)
    if case["ice"]:
        mask = coverage(case["size"], case["ice"])
        px, py = np.meshgrid(np.arange(w), np.arange(h))
        ty = ((2*h - 2*py - 1) * texture.shape[0] // (2*h)) % texture.shape[0]
        tx = ((2*px + 1) * texture.shape[1] // (2*h)) % texture.shape[1]
        sample = texture[ty, tx]
        composite = linear(sample[..., :3]) + expected * (1 - sample[..., 3:4])
        expected[mask] = composite[mask]
    if case["blackout"] > .01:
        original = next(c for c in reference["blackout"] if c["factor"] == case["blackout"])
        outer = original["vertices"][0]["color"][3] / 255
        inner = original["vertices"][2]["color"][3] / 255
        alpha = inner + (outer - inner) * np.maximum(abs(2*x - 1), abs(2*y - 1))
        expected *= 1 - alpha[..., None]
    expected = np.rint(srgb(expected) * 255).astype(np.int16)
    difference = abs(actual - expected).max(axis=2)
    edge = np.zeros((h,w), dtype=bool)
    edge[1:,:] |= mask[1:,:] != mask[:-1,:]
    edge[:-1,:] |= mask[1:,:] != mask[:-1,:]
    edge[:,1:] |= mask[:,1:] != mask[:,:-1]
    edge[:,:-1] |= mask[:,1:] != mask[:,:-1]
    # Original GPU vertex snapping is not represented by CPU float geometry.
    # Keep the complete error count, and constrain any coverage mismatch to the
    # one-pixel border. Never hide texture/color errors inside the covered area.
    bad = difference > 2
    checks[case["name"]] = {"size": [w, h], "original_mesh_covered_pixels": int(mask.sum()), "maximum_rgb_error": int(difference.max()), "pixels_over_two_byte_tolerance": int(bad.sum()), "one_pixel_edge_band": int(edge.sum()), "interior_pixels_over_tolerance": int((bad & ~edge).sum()), "mean_rgb_error": float(abs(actual - expected).mean())}

checks["resize_restore_identical"] = (ROOT / "validation/overlays-native-frost.png").read_bytes() == (ROOT / "validation/overlays-native-restored.png").read_bytes()
fixture_hash = hashlib.sha256((ROOT / "tests/fixtures/overlays24/reference.json").read_bytes()).hexdigest()
cold = json.loads((ROOT / "validation/overlays-native-cold-report.json").read_text())
cold_image = np.asarray(Image.open(ROOT / "validation/overlays-native-cold.png").convert("RGBA"))
natural = {"authoritative_material_factor_equal": cold["authoritative_vitals"]["ice"] == cold["material_factors"][0], "render_uniform_injection": cold["render_uniform_injection"], "world_render_is_opaque": bool((cold_image[..., 3] == 255).all()), "temperature": cold["authoritative_vitals"]["temperature"], "ice": cold["authoritative_vitals"]["ice"]}
result = {"scope": "Original queued mesh coverage and byte-alpha gradient, composed independently in Bevy linear color space. No original full-scene GPU claim.", "fixture_sha256": fixture_hash, "checks": checks, "cold_gameplay": natural}
(ROOT / "validation/overlays-native-pixels.json").write_text(json.dumps(result, indent=2))
print(json.dumps(result, indent=2))
assert all(c["interior_pixels_over_tolerance"] == 0 and c["pixels_over_two_byte_tolerance"] <= 8 for c in checks.values() if isinstance(c, dict))
assert checks["resize_restore_identical"]
assert natural["authoritative_material_factor_equal"] and natural["world_render_is_opaque"] and not natural["render_uniform_injection"]
assert natural["temperature"] < 6 and natural["ice"] > .1
