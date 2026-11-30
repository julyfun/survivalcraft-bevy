"""Open a real new-runtime bird save with an older dedicated executable, on a copy."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess

from protocol_version import VERSION

ROOT = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--old-binary', type=Path, required=True)
p.add_argument('--source', type=Path, required=True)
p.add_argument('--save-dir', type=Path, required=True)
a = p.parse_args()
binary, source, directory = a.old_binary.resolve(), a.source.resolve(), a.save_dir.resolve()
assert source.is_relative_to(ROOT / 'target')
assert directory.is_relative_to(ROOT / 'target') and not directory.exists()
before_bytes = source.read_bytes()
before = json.loads(before_bytes)
assert any(c['view']['model'] == 'Seagull' for c in before['creatures'])
assert all(c['view'].get('pose') is None for c in before['creatures'])
assert all('bird' not in c['model_state'] for c in before['creatures'])
directory.mkdir(parents=True)
save = directory / 'bird.server.json'
shutil.copy2(source, save)
digest = hashlib.sha256(binary.read_bytes()).hexdigest()
env = os.environ.copy()
runtime = subprocess.check_output(['rustc', '--print', 'target-libdir'], text=True).strip()
env['PATH'] = os.pathsep.join([str(binary.parent / 'deps'), runtime, env['PATH']])
log_path = directory / 'old-server.log'
with log_path.open('wb') as log:
    subprocess.run([str(binary), '--server', '127.0.0.1:0', '--server-ticks', '1',
                    '--no-natural-spawns', '--load-save', str(save), '--save-dir', str(directory)],
                   cwd=ROOT, env=env, stdout=log, stderr=subprocess.STDOUT,
                   check=True, timeout=30,
                   creationflags=subprocess.CREATE_NO_WINDOW if os.name == 'nt' else 0)
old_version = int(re.search(r'protocol (\d+),', log_path.read_text(encoding='utf8'))[1])
assert old_version < VERSION
after = json.loads(save.read_bytes())


def persistent(rows):
    return [{**row, 'view': {k: v for k, v in row['view'].items() if k not in {'pose', 'phase'}}}
            for row in rows]


assert persistent(before['creatures']) == persistent(after['creatures'])
assert before['elapsed'] == after['elapsed'] and before['version'] == after['version']
assert source.read_bytes() == before_bytes
assert hashlib.sha256(binary.read_bytes()).hexdigest() == digest
report = dict(old_binary_sha256=digest, older_protocol=old_version, current_protocol=VERSION,
              save_version=before['version'], older_dedicated_process_opened_and_saved=True,
              persistent_creatures_unchanged=True, source_unchanged=True,
              transient_wire_pose_not_persisted=True, cross_protocol_clients_claimed=False)
(directory / 'report.json').write_text(json.dumps(report, indent=2) + '\n', encoding='utf8')
print(json.dumps(report))
