"""Exercise the Join Server dialog through ordinary picking and text events."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess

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
for locale in ['zh-CN', 'en-US']:
    case = output / locale
    case.mkdir()
    report_path = ROOT / f'validation/server-entry-native-{locale}.json'
    previous = report_path.read_bytes() if report_path.exists() else None
    try:
        with (case / 'native.log').open('wb') as log:
            process = subprocess.Popen([str(binary), '--capture-server-entry', '--locale', locale,
                                        '--save-dir', str(case / 'save')], cwd=ROOT,
                                       env=environment(binary), stdout=log, stderr=subprocess.STDOUT,
                                       creationflags=subprocess.CREATE_NO_WINDOW if os.name == 'nt' else 0)
            try:
                assert process.wait(timeout=160) == 0, (case / 'native.log').read_text(errors='replace')[-3000:]
            finally:
                if process.poll() is None:
                    process.kill()
                    process.wait(timeout=5)
        report = json.loads(report_path.read_bytes())
        assert set(report['images']) == {'home', 'join', 'invalid-address', 'connection-failed', 'local-return', 'escape-return'}
        assert report['ordinary_picking_and_keyboard_events']
        assert not report['core_session_or_camera_injection'] and not report['physical_input_claimed']
        assert report['worlds'] == 0 and not (case / 'save').exists()
        for state in report['states']:
            assert not state['connected'] and not state['started'] and not state['entries']
        for name in report['images'].values():
            source = ROOT / 'validation' / name
            with Image.open(source) as image:
                assert image.size == (1180, 720)
                assert len(image.convert('RGB').getcolors(1_000_000) or []) > 100
            shutil.copy2(source, case / name)
        shutil.copy2(report_path, case / 'report.json')
        row = dict(locale=locale, screenshots=len(report['images']), canceled_back_to_local=True)
        cases.append(row)
        print(row, flush=True)
    finally:
        if previous is not None:
            report_path.write_bytes(previous)
assert hashlib.sha256(binary.read_bytes()).hexdigest() == sha
(output / 'report.json').write_text(json.dumps(dict(binary_sha256=sha, cases=cases), indent=2) + '\n', encoding='utf8')
