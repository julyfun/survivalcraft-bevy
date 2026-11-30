"""Replay the current frontend after native font changes, preserving older reports."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import time

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument("--binary", type=Path, required=True)
p.add_argument("--save-dir", type=Path, required=True)
a = p.parse_args()
binary = a.binary.resolve()
directory = a.save_dir.resolve()
assert directory.is_relative_to(ROOT / "target") and not directory.exists()
directory.mkdir(parents=True)
env = os.environ.copy()
if os.name == 'nt':
    env.setdefault('WGPU_BACKEND', 'dx12')
env["PATH"] = os.pathsep.join([str(binary.parent / "deps"), subprocess.check_output(
    ["rustc", "--print", "target-libdir"], text=True).strip(), env["PATH"]])
sha = hashlib.sha256(binary.read_bytes()).hexdigest()
cases = []
for locale, properties in [("en-US", False), ("zh-CN", False), ("zh-CN", True)]:
    prefix = "world-properties" if properties else "world-menu"
    case = directory / f"{prefix}-{locale}"
    case.mkdir()
    report_path = ROOT / f"validation/{prefix}-native-{locale}.json"
    previous = report_path.read_bytes() if report_path.exists() else None
    started = time.time_ns()
    try:
        with (case / "native.log").open("wb") as log:
            process = subprocess.Popen([str(binary), f"--capture-{prefix}", "--locale", locale,
                                        "--save-dir", str(case / "save")], cwd=ROOT, env=env,
                                       stdout=log, stderr=subprocess.STDOUT,
                                       creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0)
            deadline = time.monotonic()+160
            try:
                while process.poll() is None:
                    if b'panicked at' in (case / "native.log").read_bytes():
                        raise AssertionError(f"Native UI panic: {case / 'native.log'}")
                    if time.monotonic() > deadline:
                        raise subprocess.TimeoutExpired(process.args, 160)
                    time.sleep(.1)
                if process.returncode:
                    raise subprocess.CalledProcessError(process.returncode, process.args)
            finally:
                if process.poll() is None:
                    process.kill()
                    process.wait(timeout=5)
        assert report_path.stat().st_mtime_ns >= started
        report = json.loads(report_path.read_bytes())
        assert report["ordinary_picking_and_keyboard_events"]
        assert not report["core_session_or_camera_injection"] and not report["physical_input_claimed"]
        assert report["worlds"] == 1
        # The replay ends on the world list, where editable fields are gone.
        # The native observer asserts each live field's font on every frame.
        assert report["editable_font_labels"] == 0
        assert len(report["images"]) == (20 if properties else 29)
        evidence = case / "validation"
        evidence.mkdir()
        shutil.copy2(report_path, evidence / "report.json")
        assert report["loading_image"], "Loading screen was not captured"
        shutil.copy2(ROOT / "validation" / report["loading_image"], evidence / report["loading_image"])
        for name in report["images"].values():
            path = ROOT / "validation" / name
            assert path.stat().st_mtime_ns >= started
            with Image.open(path) as image:
                assert image.size == (1180, 720)
                assert len(image.convert("RGB").getcolors(1_000_000) or []) > 100
            shutil.copy2(path, evidence / path.name)
        saves = list((case / "save" / "Worlds").glob("*/world.server.json"))
        assert len(saves) == 1
        saved = json.loads(saves[0].read_bytes())
        assert saved["seed"] == 1552 and saved["world_settings"]["WorldSeedString"] == "42"
        assert len(saved["players"]) == 1
        row = dict(locale=locale, properties=properties, screenshots=len(report["images"]),
                   ordinary_create_load_save_delete=True, original_framebuffer_compared=False)
        cases.append(row)
        print(row, flush=True)
    finally:
        if previous is not None:
            report_path.write_bytes(previous)
assert hashlib.sha256(binary.read_bytes()).hexdigest() == sha
(directory / "report.json").write_text(json.dumps(dict(binary_sha256=sha, cases=cases), indent=2) + "\n", encoding="utf8")
