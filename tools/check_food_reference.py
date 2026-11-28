"""Check the independent original food corpus and the deliberately staged scope."""
import hashlib
import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BASE = '8e436df'


def read(path):
    return json.loads((ROOT / path).read_bytes())


manifest = read('tests/fixtures/food24/manifest.json')
repeated = []
for row in manifest['files']:
    data = (ROOT / row['file']).read_bytes()
    assert hashlib.sha256(data).hexdigest() == row['sha256']
    assert len(data) == row['bytes']
    other = 'eat.json' if row['file'].endswith('/eat.json') else 'properties.json'
    assert data == (ROOT / 'target/food-reference-repeat' / other).read_bytes()
    repeated.append(row)
source = read('tests/fixtures/food24/eat.json')
assert len(source['metadata']) == 3900 and len(source['cases']) == 247
assert len(source['traces']) == 20 and sum(len(t['frames']) for t in source['traces']) == 200
assert len(source['processing']) == 96
rea = read('validation/food-rea-evidence.json')
assert len(rea['methods']) == 29
assert all(m['status'] == 'present' and m['truncated'] == 0 for m in rea['methods'])
callers = read('validation/food-eat-callers.json')
assert callers['managed_methods_inspected'] == 8961 and len(callers['pages']) == 23
assert all(p['coverage']['state'] == 'complete' for p in callers['pages'])
assert [c['caller'] for c in callers['callers']] == ['Game.ComponentClothing.ProcessSlotItems']
port = read('validation/food-source-report.json')
assert port['total_calls'] == 543 and port['scalar_and_random_differences'] == 0
assert not port['live_integration'] and not port['full_sickness_progression']
main = (ROOT / 'src/main.rs').read_text(encoding='utf8')
assert '#[cfg(test)]\nmod food;' in main and '#[cfg(test)]\nmod food_parity;' in main
scalar = (ROOT / 'src/food.rs').read_text(encoding='utf8')
for token in ['WindowEvent', 'KeyCode', 'MouseButton', 'PrimaryWindow', 'UiScale', 'ImageNode']:
    assert token not in scalar
old = set(subprocess.check_output(
    ['git', 'ls-tree', '-r', '--name-only', BASE, 'tests/fixtures', 'src/data'], cwd=ROOT
).decode().splitlines())
changed = set(subprocess.check_output(
    ['git', 'diff', '--name-only', BASE, '--', 'tests/fixtures', 'src/data'], cwd=ROOT
).decode().splitlines())
assert not old.intersection(changed), sorted(old.intersection(changed))
unchanged = ['src/protocol.rs', 'src/authority.rs', 'src/clothing_server.rs',
             'src/metabolism.rs', 'src/server.rs', 'src/wire.rs', 'src/client.rs']
for path in unchanged:
    previous = subprocess.check_output(['git', 'show', f'{BASE}:{path}'], cwd=ROOT)
    assert previous.replace(b'\r\n', b'\n') == (ROOT / path).read_bytes().replace(b'\r\n', b'\n')
test = (ROOT / 'target/food-source-tests.log').read_text(encoding='utf8', errors='replace')
assert '1 passed; 0 failed; 0 ignored' in test
clippy = (ROOT / 'target/food-clippy.log').read_text(encoding='utf8', errors='replace')
assert 'Finished' in clippy and 'error:' not in clippy
report = dict(baseline=BASE, independently_reexported=repeated,
              source_property_observations=3900, source_calls=543,
              REA_complete_anchors=29, paged_managed_methods=8961,
              old_fixture_and_data_paths_unchanged=len(old),
              runtime_and_protocol_paths_unchanged=unchanged,
              targeted_source_test=dict(passed=1, failed=0, ignored=0),
              strict_clippy=True, live_integration=False, full_sickness_progression=False,
              local_TCP_native_or_device_audio_acceptance_claimed=False,
              mobile_UI_or_touch_implemented=False)
(ROOT / 'validation/food-reference-audit.json').write_text(
    json.dumps(report, indent=2) + '\n', encoding='utf8'
)
print(json.dumps(report, indent=2))
