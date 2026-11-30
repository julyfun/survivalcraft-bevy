"""Observe live server fish through client bones, materials and GPU screenshots."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import time

from PIL import Image, ImageStat

ROOT = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--binary", type=Path, required=True)
parser.add_argument("--save-dir", type=Path, required=True)
parser.add_argument("--templates", nargs="+", default=["Bass_Freshwater", "Ray_Brown", "Shark_Tiger", "Orca"])
args = parser.parse_args()
exe, directory = args.binary.resolve(), args.save_dir.resolve()
assert directory.is_relative_to(ROOT / "target") and not directory.exists()
directory.mkdir(parents=True)
digest = hashlib.sha256(exe.read_bytes()).hexdigest()
env = os.environ.copy()
runtime = subprocess.check_output(["rustc", "--print", "target-libdir"], text=True).strip()
env["PATH"] = os.pathsep.join([str(exe.parent / "deps"), runtime, env["PATH"]])
env.setdefault("WGPU_BACKEND", "dx12")
results = []
for template in args.templates:
    case = directory / template
    case.mkdir()
    command = [str(exe), "--capture-fish-model", template, "--creative", "--locale",
               "en-US", "--save-dir", str(case / "world")]
    started = time.time_ns()
    with (case / "run.log").open("wb") as log:
        subprocess.run(command, cwd=ROOT, env=env, stdout=log, stderr=subprocess.STDOUT,
                       check=True, timeout=100,
                       creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0)
    report = ROOT / f"validation/fish-native-{template}.json"
    assert report.stat().st_mtime_ns >= started
    data = json.loads(report.read_bytes())
    assert data["template"] == template and data["saved"]
    assert not data["post_runtime_core_session_camera_or_pose_injection"]
    assert not data["physical_input_claimed"]
    assert len(data["records"]) == 2
    tails = []
    model = {"Bass_Freshwater": "Bass", "Bass_Sea": "Bass", "Ray_Brown": "Ray", "Ray_Yellow": "Ray"}.get(template, template)
    raw = (ROOT / f"assets/imported/Models/{model}.glb").read_bytes()
    size = struct.unpack_from("<I", raw, 12)[0]
    gltf = json.loads(raw[20:20 + size])
    primitive_count = sum(len(mesh["primitives"]) for mesh in gltf["meshes"])
    expected_bones = {node["name"] for node in gltf["nodes"]
                      if node.get("name") in {"Body", "Tail1", "Tail2", "Jaw"}}
    for record in data["records"]:
        assert record["matrix_error"] < 1e-5
        assert record["meshes"] > 0 and record["visible_meshes"] > 0
        assert record["meshes"] == primitive_count
        assert expected_bones <= {bone["name"] for bone in record["bones"]}
        assert record["texture"] == f"imported/Textures/Creatures/{template}.png"
        pose = record["applied_pose"]["rig"]
        assert pose["model"] == "fish", pose
        tails.append(pose["pose"]["tails"])
        assert any(bone["name"].startswith("Tail") for bone in record["bones"])
    delta = max(abs(a - b) for va, vb in zip(*tails) for a, b in zip(va, vb))
    assert delta >= 0.04
    assert data["records"][1]["tick"] > data["records"][0]["tick"]
    for index in range(2):
        path = ROOT / f"validation/fish-native-{template}-{index}.png"
        assert path.stat().st_mtime_ns >= started
        with Image.open(path) as image:
            assert image.size == (1180, 720)
            assert max(ImageStat.Stat(image.convert("RGB")).stddev) > 3
            # The private tank is teal. Require visible neutral/brown fish pixels,
            # excluding the white crosshair and the held item/HUD. Frustum flags
            # alone also pass when the original water fog completely hides a fish.
            crop = image.convert("RGB").crop((250, 170, 750, 520))
            rgb = crop.tobytes()
            pixels = zip(rgb[0::3], rgb[1::3], rgb[2::3])
            foreground = sum(1 for i, (r, g, b) in enumerate(pixels)
                             if not (580 <= 250 + i % 500 <= 600 and 350 <= 170 + i // 500 <= 375)
                             and r >= g * .75 and r >= b * .75 and r + g + b > 35)
            assert foreground >= 50, (template, index, foreground, "Fish hidden by fog or outside crop")
            data.setdefault("foreground_pixels", []).append(foreground)
        shutil.copy2(path, case / path.name)
    shutil.copy2(report, case / report.name)
    data["tail_delta"] = delta
    results.append(data)
    print(f"{template}: two live rendered poses, replicated matrices and Save passed", flush=True)
assert hashlib.sha256(exe.read_bytes()).hexdigest() == digest
(directory / "report.json").write_text(json.dumps({"binary_sha256": digest, "cases": results},
                                                 indent=2) + "\n", encoding="utf8")
