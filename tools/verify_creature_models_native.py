"""Native resource/skin acceptance in a declared paused gallery; no user worlds."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import time

ROOT = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument("--binary", type=Path, required=True)
p.add_argument("--save-dir", type=Path, required=True)
a = p.parse_args()
exe, directory = a.binary.resolve(), a.save_dir.resolve()
assert directory.is_relative_to(ROOT / "target") and not directory.exists(), "Fresh target directory required"
directory.mkdir(parents=True)
env = os.environ.copy()
runtime = subprocess.check_output(["rustc", "--print", "target-libdir"], text=True).strip()
env["PATH"] = os.pathsep.join([str(exe.parent / "deps"), runtime, env["PATH"]])
results = []
for creative, locale, dpi in [(True, "zh-CN", 1), (False, "en-US", 2)]:
    case = directory / f"{'creative' if creative else 'survival'}-{locale}-dpi{dpi}"
    case.mkdir()
    args = [str(exe), "--capture-creature-models", "--locale", locale,
            "--capture-hotbar-dpi", str(dpi), "--save-dir", str(case / "save")]
    if creative:
        args.append("--creative")
    started = time.time_ns()
    with (case / "run.log").open("wb") as log:
        subprocess.run(args, cwd=ROOT, env=env, stdout=log, stderr=subprocess.STDOUT,
                       check=True, timeout=60,
                       creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0)
    report = ROOT / "validation/creature-models-native.json"
    image = ROOT / "validation/creature-models-native.png"
    assert report.stat().st_mtime_ns >= started and image.stat().st_mtime_ns >= started
    data = json.loads(report.read_bytes())
    species = {r["template"]: r for r in data["species"]}
    assert set(species) == {"Bass_Sea", "Bass_Freshwater", "Ray_Yellow", "Ray_Brown",
                            "Seagull", "Shark_Tiger", "Cow_Brown", "Ostrich"}
    assert all(r["meshes"] > 0 and r["texture"].endswith(f"/{name}.png") for name, r in species.items())
    assert species["Bass_Sea"]["model"] == species["Bass_Freshwater"]["model"] == "Bass"
    assert species["Ray_Brown"]["model"] == species["Ray_Yellow"]["model"] == "Ray"
    for record in species.values():
        raw = (ROOT / f"assets/imported/Models/{record['model']}.glb").read_bytes()
        size = struct.unpack_from("<I", raw, 12)[0]
        gltf = json.loads(raw[20:20 + size])
        expected = sum(len(mesh["primitives"]) for mesh in gltf["meshes"])
        assert record["meshes"] == expected, (record["template"], record["meshes"], expected)
    shutil.copy2(report, case / report.name)
    shutil.copy2(image, case / image.name)
    data.update(locale=locale, dpi=dpi, creative=creative)
    results.append(data)
    print(f"{locale} DPI {dpi}: eight native models and actual skin textures passed", flush=True)
(directory / "report.json").write_text(json.dumps({"binary_sha256": hashlib.sha256(exe.read_bytes()).hexdigest(),
    "cases": results}, indent=2) + "\n", encoding="utf8")
