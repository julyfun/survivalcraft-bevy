"""Verify stepped water/magma, cactus support and seasonal leaf drops on GPU."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import time

from PIL import Image
from native_runtime import environment

ROOT = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--binary', type=Path, required=True)
parser.add_argument('--save-dir', type=Path, required=True)
args = parser.parse_args()
binary, output = args.binary.resolve(), args.save_dir.resolve()
assert output.is_relative_to(ROOT / 'target') and not output.exists()
output.mkdir(parents=True)
sha = hashlib.sha256(binary.read_bytes()).hexdigest()
cases = []
for fluid, block in [('water', 18), ('magma', 92)]:
    for locale in ['zh-CN', 'en-US']:
        case = output / f'{fluid}-{locale}'
        case.mkdir()
        report_path = ROOT / f'validation/terrain-edge-{block}-{locale}.json'
        previous = report_path.read_bytes() if report_path.exists() else None
        try:
            with (case / 'native.log').open('wb') as log:
                process = subprocess.Popen([str(binary), '--capture-terrain-edge', fluid,
                                            '--locale', locale, '--save-dir', str(case / 'save')],
                                           cwd=ROOT, env=environment(binary), stdout=log, stderr=subprocess.STDOUT,
                                           creationflags=subprocess.CREATE_NO_WINDOW if os.name == 'nt' else 0)
                try:
                    deadline = time.monotonic() + 85
                    while process.poll() is None:
                        assert b'panicked at' not in (case / 'native.log').read_bytes(), case / 'native.log'
                        if time.monotonic() > deadline:
                            raise subprocess.TimeoutExpired(process.args, 85)
                        time.sleep(.2)
                    assert process.returncode == 0, case / 'native.log'
                finally:
                    if process.poll() is None:
                        process.kill()
                        process.wait(timeout=5)
            report = json.loads(report_path.read_bytes())
            assert report['ordinary_inputs'] and not report['post_runtime_injection'] and report['saved']
            assert [r['stage'] for r in report['records']] == ['before', 'first-spread', 'leaves', 'cactus', 'support-broken']
            flow = report['records'][1]
            assert len(flow['fluids']) >= 2
            if block == 92:
                assert flow['fire_cells'] > 0
            assert any(r['leaf_drops'] for r in report['records'])
            for row in report['records']:
                source = ROOT / row['image']
                with Image.open(source) as image:
                    assert image.size == (1180, 720)
                    assert len(image.convert('RGB').getcolors(1_000_000) or []) > 100
                shutil.copy2(source, case / source.name)
            shutil.copy2(report_path, case / 'report.json')
            row = dict(fluid=fluid, locale=locale, screenshots=5, first_spread_cells=len(flow['fluids']), fire_cells=flow['fire_cells'])
            cases.append(row)
            print(row, flush=True)
        finally:
            if previous is not None:
                report_path.write_bytes(previous)
assert hashlib.sha256(binary.read_bytes()).hexdigest() == sha
(output / 'report.json').write_text(json.dumps(dict(binary_sha256=sha, cases=cases), indent=2) + '\n', encoding='utf8')
