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
if os.name == 'nt':
    env.setdefault('WGPU_BACKEND', 'dx12')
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
                       timeout=180, check=True,
                       creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0)
    evidence = case / "validation"
    evidence.mkdir()
    phases = [("hotbar", True), ("inventory", False), ("returned", True), ("self-view", False), ("inventory-return", False)]
    if not creative:
        phases.append(("crafting-preview", False))
    for phase, playing in phases:
        report = ROOT / f"validation/hud-feedback-{mode}-{phase}.json"
        assert report.stat().st_mtime_ns >= started, "Stale capture"
        data = json.loads(report.read_bytes())
        assert data["playing"] is playing
        if phase=="self-view":
            assert data["clothing_open"] and data["portrait_pixels"]>1000
        else:
            assert not data["clothing_open"]
        assert data["native_font_labels"] > 0
        if phase == "crafting-preview":
            assert data["preview_frames"] >= 8
            assert data["crafting"]["slots"][4] == {"value": 21, "count": 12}
        else:
            assert data["inventory"]["slots"][0] == {"value": 9, "count": 9999 if creative else 3}
        image = ROOT / data["image"]
        assert image.stat().st_mtime_ns >= started and image.stat().st_size > 1000
        shutil.copy2(image, evidence / image.name)
        shutil.copy2(report, evidence / report.name)
    save = next((case / "save").glob("*.server.json"))
    options_report=ROOT/f"validation/feedback-options-{mode}.json"
    assert options_report.stat().st_mtime_ns>=started
    options=json.loads(options_report.read_bytes())
    assert options['normal_picking_and_keyboard'] and options['save_acknowledged']
    assert not options['post_runtime_options_session_core_camera_or_pose_injection']
    assert [r['stage'] for r in options['records']]==['performance-on','settings','performance-off','starter-on','performance-restored']
    for record in options['records']:
        assert record['atlas_mip_levels']==5
        assert 'mipmap_filter: Linear' in record['atlas_sampler'] and 'lod_max_clamp: 4.0' in record['atlas_sampler']
        assert record['overlay_displayed']==record['performance']
        if record['performance']:
            assert record['fps']>0 and record['cpu_ms']>=0
            assert record['text'].startswith('FPS ') and 'GPU ' in record['text']
        image=ROOT/record['image'];assert image.stat().st_mtime_ns>=started
        shutil.copy2(image,evidence/image.name)
    assert options['records'][2]['playing'] and not options['records'][2]['overlay_displayed']
    assert options['records'][3]['starter_chests']
    preferences=json.loads((case/'save/client-options.json').read_bytes())
    assert preferences['performance'] and not preferences['starter_chests']
    shutil.copy2(options_report,evidence/options_report.name)
    saved = json.loads(save.read_bytes())
    assert any(v["view"]["inventory"]["slots"][0]["value"] == 9 for v in saved["players"].values())
    results.append({"mode": mode, "locale": locale, "dpi": dpi, "screenshots": len(phases)+len(options['records']),
                    "settings_screenshots":len(options['records']),"performance_toggle":True,
                    "starter_option_persisted_then_restored":True,"atlas_mip_levels":5,
                    "gpu_timestamps_available":any(r['gpu_ms'] is not None for r in options['records']),
                    "self_view_body_pixels": True, "original_native_font": True,
                    "craft_preview_frames_checked": not creative,
                    "pickup_to_hotbar": True, "open_close_by_picking": True, "persisted": True})
    print(results[-1], flush=True)
(directory / "report.json").write_text(json.dumps(results, indent=2) + "\n", encoding="utf8")
