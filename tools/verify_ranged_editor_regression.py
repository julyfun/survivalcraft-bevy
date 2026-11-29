"""Run the existing original weapon-editor course with the current ranged binary.

Keep historical reports byte-for-byte; give this phase's new observations their own names.
"""
import json
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
mode = sys.argv[sys.argv.index('--mode') + 1] if '--mode' in sys.argv else 'Survival'
locale = sys.argv[sys.argv.index('--locale') + 1] if '--locale' in sys.argv else 'en-US'
dpi = sys.argv[sys.argv.index('--dpi') + 1] if '--dpi' in sys.argv else '1'
stem = f'weapon-editor-native-{mode}-{locale}-dpi{dpi}'
names = [f'validation/{stem}{suffix}.json' for suffix in ['', '-check']]
original = {name: subprocess.check_output(['git', 'show', '0b02e76:' + name], cwd=ROOT) for name in names}
for name in names:
    assert subprocess.check_output(['git', 'hash-object', name], cwd=ROOT).strip() == subprocess.check_output(['git', 'rev-parse', '0b02e76:' + name], cwd=ROOT).strip()
try:
    subprocess.run([sys.executable, str(ROOT / 'tools/verify_weapon_editor_native.py'), *sys.argv[1:]], cwd=ROOT, check=True)
    for name in names:
        output = ROOT / name.replace('weapon-editor-native-', 'ranged-editor-regression-')
        assert not output.exists()
        output.write_bytes((ROOT / name).read_bytes())
finally:
    for name, data in original.items():
        path = ROOT / name
        temporary = path.with_suffix('.historical-restore.tmp')
        temporary.write_bytes(data)
        os.replace(temporary, path)
print(json.dumps(dict(editor_regression=stem, historical_reports_restored=True)))
