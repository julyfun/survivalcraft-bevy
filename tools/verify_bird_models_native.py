"""Observe live server bird through client bones, materials and GPU screenshots."""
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
from check_bird_native_pixels import measure

ROOT = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--binary", type=Path, required=True)
parser.add_argument("--save-dir", type=Path, required=True)
parser.add_argument("--templates", nargs="+", default=["Raven", "Sparrow", "Duck", "Pigeon", "Seagull"])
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
    command = [str(exe), "--capture-bird-model", template, "--creative", "--locale",
               "en-US", "--save-dir", str(case / "world")]
    started = time.time_ns()
    with (case / "run.log").open("wb") as log:
        subprocess.run(command, cwd=ROOT, env=env, stdout=log, stderr=subprocess.STDOUT,
                       check=True, timeout=100,
                       creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0)
    report = ROOT / f"validation/bird-native-{template}.json"
    assert report.stat().st_mtime_ns >= started
    data = json.loads(report.read_bytes())
    assert data["template"] == template and data["saved"]
    assert not data["post_runtime_core_session_camera_or_pose_injection"]
    assert not data["physical_input_claimed"]
    assert len(data["records"]) == 2
    wings = []
    model = template
    raw = (ROOT / f"assets/imported/Models/{model}.glb").read_bytes()
    size = struct.unpack_from("<I", raw, 12)[0]
    gltf = json.loads(raw[20:20 + size])
    original_bones = json.loads((ROOT / "tests/fixtures/bird-model24/reference.json").read_bytes())["models"][model]
    nodes = {node["name"]: (index, node) for index, node in enumerate(gltf["nodes"]) if "mesh" not in node}
    parents = {child: index for index, node in enumerate(gltf["nodes"]) for child in node.get("children", [])}
    for bone in original_bones:
        index, node = nodes[bone["name"]]
        assert struct.pack("<16f", *node["matrix"]) == struct.pack("<16f", *bone["rest"])
        expected_parent = None if bone["parent"] < 0 else nodes[original_bones[bone["parent"]]["name"]][0]
        assert parents.get(index) == expected_parent
    data.update(asset_rest_matrices_f32_exact=True, asset_bone_hierarchy_matches_original=True)
    primitive_count = sum(len(mesh["primitives"]) for mesh in gltf["meshes"])
    expected_bones = {node["name"] for node in gltf["nodes"]
                      if node.get("name") in {"Body", "Head", "Neck", "Wing1", "Wing2", "Leg1", "Leg2"}}
    for record in data["records"]:
        assert record["matrix_error"] < 1e-5
        assert record["meshes"] > 0 and record["visible_meshes"] > 0
        assert record["meshes"] == primitive_count
        assert expected_bones <= {bone["name"] for bone in record["bones"]}
        assert record["texture"] == f"imported/Textures/Creatures/{template}.png"
        pose = record["applied_pose"]["rig"]
        assert pose["model"] == "bird", pose
        wings.append(pose["pose"]["wing"])
        assert any(bone["name"].startswith("Wing") for bone in record["bones"])
    delta = abs(wings[1]-wings[0])
    assert delta >= 0.04
    assert data["records"][1]["tick"] > data["records"][0]["tick"]
    for index in range(2):
        path = ROOT / f"validation/bird-native-{template}-{index}.png"
        assert path.stat().st_mtime_ns >= started
        with Image.open(path) as image:
            assert image.size == (1180, 720)
            assert max(ImageStat.Stat(image.convert("RGB")).stddev) > 3
            pixels = measure(image)
            data.setdefault("foreground_pixels", []).append(pixels["foreground_pixels"])
            data.setdefault("negative_control_pixels", []).append(pixels["negative_control_pixels"])
        shutil.copy2(path, case / path.name)
    shutil.copy2(report, case / report.name)
    data["wing_delta"] = delta
    results.append(data)
    print(f"{template}: two live rendered poses, replicated matrices and Save passed", flush=True)
assert hashlib.sha256(exe.read_bytes()).hexdigest() == digest
(directory / "report.json").write_text(json.dumps({"binary_sha256": digest, "cases": results},
                                                 indent=2) + "\n", encoding="utf8")
