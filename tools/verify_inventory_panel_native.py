"""Reuse ordinary UI transfer replays; retain new evidence and restore historical reports."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary', type=Path, required=True)
p.add_argument('--save-dir', type=Path, required=True)
a = p.parse_args()
binary = a.binary.resolve()
directory = a.save_dir.resolve()
assert ROOT / 'target' in directory.parents and not directory.exists()
directory.mkdir(parents=True)
tracked = subprocess.check_output(['git', 'ls-tree', '-r', '--name-only', '39cc9b4', '--', 'validation'], cwd=ROOT).decode().splitlines()
historical = {name: (ROOT / name).read_bytes() for name in tracked if name.endswith('.json')}
sha = hashlib.sha256(binary.read_bytes()).hexdigest()
cases = []
try:
    for dpi, kinds in [(1, ['bag', 'creative', 'personal', 'clothing', 'table', 'furnace', 'chest']), (2, ['bag'])]:
        subprocess.run([sys.executable, str(ROOT / 'tools/verify_world_drop_native.py'), '--binary', str(binary),
                        '--save-dir', str(directory / f'dpi{dpi}'), '--kinds', *kinds, '--dpi', str(dpi)], cwd=ROOT, check=True)
        for kind in kinds:
            stem = f'world-drop-ui-{kind}-dpi{dpi}'
            raw = (ROOT / 'validation' / f'{stem}.json').read_bytes()
            report = json.loads(raw)
            new_stem = f'inventory-panel-native-{kind}-dpi{dpi}'
            (ROOT / 'validation' / f'{new_stem}.json').write_bytes(raw)
            (ROOT / 'validation' / f'{new_stem}-transfer.json').write_bytes((ROOT / 'validation' / f'{stem}-check.json').read_bytes())
            images = []
            for stage, name in report['images'].items():
                path = ROOT / 'validation' / name
                with Image.open(path) as image:
                    # Source XML panel is centered 614x382 at the normal .7 UI scale.
                    # The bottom strip lies below all six panels' controls and grids.
                    width, height = image.size
                    scale = min(width / (850 / .7), height / ((850 / .7) * 9 / 16))
                    left, top = (width - 614 * scale) / 2, (height - 382 * scale) / 2
                    points = [(round(left + x * scale), round(top + y * scale))
                              for x in range(80, 535, 15) for y in range(361, 372, 3)]
                    rgb = image.convert('RGB')
                    values = [rgb.getpixel(point) for point in points]
                    error = max(max(abs(x - y) for x, y in zip(value, (108, 103, 92))) for value in values)
                    assert error <= 1, (kind, dpi, stage, error, values[:5])
                images.append(dict(stage=int(stage), file=name, sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
                                   background_samples=len(points), maximum_rgb_error=error))
            cases.append(dict(kind=kind, dpi=dpi, images=images, ordinary_transfer_and_save_checked=True))
finally:
    for name, raw in historical.items():
        path = ROOT / name
        if path.read_bytes() != raw:
            temp = path.with_suffix('.json.restore')
            temp.write_bytes(raw)
            os.replace(temp, path)
assert hashlib.sha256(binary.read_bytes()).hexdigest() == sha
result = dict(binary_sha256=sha, cases=cases, native_processes=len(cases),
              images=sum(len(case['images']) for case in cases), original_framebuffer_compared=False,
              physical_input_claimed=False, post_runtime_simulation_injection=False,
              historical_reports_restored=True)
(ROOT / 'validation/inventory-panel-native-report.json').write_text(json.dumps(result, indent=2) + '\n', encoding='utf8')
print(json.dumps(result, indent=2))
