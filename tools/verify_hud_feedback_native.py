"""Private native picking, pickup and hotbar acceptance; never opens user saves."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import time

ROOT = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument("--binary", type=Path, required=True)
p.add_argument("--save-dir", type=Path, required=True)
a = p.parse_args()
exe = a.binary.resolve()
directory = a.save_dir.resolve()
assert directory.is_relative_to(ROOT / "target") and not directory.exists(), "Fresh target directory required"
directory.mkdir(parents=True)
env = os.environ.copy()
runtime = subprocess.check_output(["rustc", "--print", "target-libdir"], text=True).strip()
env["PATH"] = os.pathsep.join([str(exe.parent / "deps"), runtime, env["PATH"]])
results = []
for creative, locale, dpi in [(True, "zh-CN", 1), (False, "zh-CN", 1), (False, "en-US", 2)]:
    mode = "creative" if creative else "survival"
    case = directory / f"{mode}-{locale}-dpi{dpi}"
    case.mkdir()
    args = [str(exe), "--capture-feedback-ui", "--locale", locale, "--capture-hotbar-dpi", str(dpi),
            "--save-dir", str(case / "save")]
    if creative:
        args.append("--creative")
    started = time.time_ns()
    with (case / "run.log").open("wb") as log:
        subprocess.run(args, cwd=ROOT, env=env, stdout=log, stderr=subprocess.STDOUT,
                       timeout=65, check=True,
                       creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0)
    evidence = case / "validation"
    evidence.mkdir()
    for phase, playing in [("hotbar", True), ("inventory", False), ("returned", True)]:
        report = ROOT / f"validation/hud-feedback-{mode}-{phase}.json"
        assert report.stat().st_mtime_ns >= started, "Stale capture"
        data = json.loads(report.read_bytes())
        assert data["playing"] is playing
        assert data["inventory"]["slots"][0] == {"value": 9, "count": 9999 if creative else 3}
        image = ROOT / data["image"]
        assert image.stat().st_mtime_ns >= started and image.stat().st_size > 1000
        shutil.copy2(image, evidence / image.name)
        shutil.copy2(report, evidence / report.name)
    save = next((case / "save").glob("*.server.json"))
    saved = json.loads(save.read_bytes())
    assert any(v["view"]["inventory"]["slots"][0]["value"] == 9 for v in saved["players"].values())
    results.append({"mode": mode, "locale": locale, "dpi": dpi, "screenshots": 3,
                    "pickup_to_hotbar": True, "open_close_by_picking": True, "persisted": True})
    print(results[-1], flush=True)
(directory / "report.json").write_text(json.dumps(results, indent=2) + "\n", encoding="utf8")
