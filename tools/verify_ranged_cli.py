"""Rejected ranged capture configurations must not create or reuse a world."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary', type=Path, required=True)
a = p.parse_args()
binary = a.binary.resolve()
rustc = Path(subprocess.check_output(['rustup', 'which', 'rustc'], text=True).strip())
env = os.environ.copy()
env['PATH'] = os.pathsep.join([str(binary.parent / 'deps'), str(rustc.parent), env['PATH']])
fresh = ROOT / 'target/ranged-cli-rejected-fresh'
existing = ROOT / 'target/ranged-native/survival-en-prototype'
assert not fresh.exists() and existing.is_dir()
rows = []
for name, args, reason in [
    ('missing_private', ['--ranged-course'], 'fresh private --save-dir'),
    ('existing_private', ['--ranged-course', '--save-dir', str(existing)], 'fresh private --save-dir'),
    ('mixed_scene', ['--ranged-course', '--chase-course', '--save-dir', str(fresh)], 'Choose one test course'),
    ('invalid_dpi', ['--capture-ranged-ui', '--capture-ranged-dpi', '3', '--save-dir', str(fresh)], 'value in 1..2'),
    ('existing_load', ['--ranged-course', '--load-save', str(next(existing.glob('*.server.json'))), '--save-dir', str(fresh)], 'separate fresh private world'),
]:
    result = subprocess.run([str(binary), *args], cwd=ROOT, env=env, capture_output=True, timeout=10)
    assert result.returncode != 0 and reason.encode() in result.stdout + result.stderr, name
    assert not fresh.exists()
    rows.append(dict(case=name, rejected=True, no_private_directory_created=True))
report = dict(binary_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(), cases=rows)
(ROOT / 'validation/ranged-cli-rejections.json').write_text(json.dumps(report, indent=2) + '\n', encoding='utf8')
print('Five private-course guard rejections passed.')
