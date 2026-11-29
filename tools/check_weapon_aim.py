"""Audit the original weapon source gate without claiming runtime implementation."""
import gzip
import hashlib
import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BASE = '5db9f0d'
RAW_SHA = 'f1837f3cc6f180648a72901a1f5e6da58bc0550b3fa023d8175048184d9923e4'


def git(*args, **kwargs):
    return subprocess.check_output(['git', *args], cwd=ROOT, **kwargs)


def read(path):
    return json.loads((ROOT / path).read_bytes())


def sha(data):
    return hashlib.sha256(data).hexdigest()


rows = [line.split(b' ', 1) for line in git('ls-tree', '-r', '--format=%(objectname) %(path)', BASE).splitlines()]
frozen = [row for row in rows if row[1].startswith((b'tests/fixtures/', b'src/data/', b'validation/'))]
actual = git('hash-object', '--stdin-paths', input=b'\n'.join(path for _, path in frozen) + b'\n').splitlines()
assert len(actual) == len(frozen)
for (expected, path), current in zip(frozen, actual):
    assert expected == current, path
for path in ['Cargo.toml', 'Cargo.lock', '.cargo/config.toml', 'src/authority.rs', 'src/protocol.rs', 'src/server.rs', 'src/player.rs', 'src/client.rs', 'src/blast.rs', 'src/projectiles.rs']:
    assert git('diff', BASE, '--', path) == b'', path
main = (ROOT / 'src/main.rs').read_text(encoding='utf-8')
base_main = git('show', BASE + ':src/main.rs').decode('utf-8')
assert main == base_main.replace('mod weapon_editor;\n', '#[cfg(test)]\nmod weapon_aim;\nmod weapon_editor;\n', 1)
assert not any(word in (ROOT / 'src/weapon_aim.rs').read_text(encoding='utf-8') for word in ['KeyCode', 'MouseButton', 'WindowEvent', 'Fluent', 'AssetServer', 'std::fs'])

fixture = ROOT / 'tests/fixtures/weapon-aim24'
raw = gzip.decompress((fixture / 'reference.json.gz').read_bytes())
manifest = read('tests/fixtures/weapon-aim24/manifest.json')
source = json.loads(raw)
assert sha(raw) == manifest['sha256'] == RAW_SHA
assert (manifest['traces'], manifest['frames'], manifest['launches']) == (206, 566, 102)
assert len(source['traces']) == 206 and sum(len(t['frames']) for t in source['traces']) == 566
assert len(source['launches']) == 102 and source['format'] == 'WEAPON-AIM24/1'
for trace in source['traces']:
    for key in ['crouch', 'immersion', 'strength']:
        assert trace['context'][key] == trace['case'].get(key, 0), (trace['case']['name'], key)
assert source['assemblies']['Survivalcraft.exe'] == '74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
assert source['assemblies']['Engine.dll'] == '785a029edade565db29ad1aa6044cdb04674943c4dfdbf437d7ab2c0e7919fcc'
for directory in ['target/weapon-aim-reference-body-final', 'target/weapon-aim-reference-body-repeat']:
    assert (ROOT / directory / 'reference.json').read_bytes() == raw
    assert read(directory + '/manifest.json') == manifest

rea = read('validation/weapon-aim-rea-evidence.json')
assert len(rea['methods']) == 435 and all(not m['truncated'] for m in rea['methods'])
assert all(a['coverage']['state'] == 'complete' and not a['selection']['unmatched_type_names'] for a in rea['artifacts'])
body_context = read('validation/weapon-aim-body-context.json')
assert len(body_context['rows']) == 8
for row in body_context['rows']:
    assert row['actual'] == (row['requested'] if row['can_crouch'] else 0)
negative_raw = gzip.decompress((ROOT / 'target/weapon-aim-before-crouch/reference.json.gz').read_bytes())
assert sha(negative_raw) == '9ecc1a74240e92b1c340dd7a6419f05057d6348b3d3f792e0c3d363b1d3f8bbf'
negative = json.loads(negative_raw)
old = {t['case']['name']: t for t in negative['traces']}
current = {t['case']['name']: t for t in source['traces']}
assert old['Bow-hold-0.0001']['frames'][0]['snapshot']['sights_direction'] == old['Bow-hold-0']['frames'][0]['snapshot']['sights_direction']
assert current['Bow-hold-0.0001']['frames'][0]['snapshot']['sights_direction'] != current['Bow-hold-0']['frames'][0]['snapshot']['sights_direction']
aim = read('validation/weapon-aim-source-report.json')
launch = read('validation/weapon-launch-source-report.json')
assert (aim['traces'], aim['frames']) == (206, 566)
assert (aim['projectiles'], aim['sounds']) == (105, 187)
assert (launch['cases'], launch['accepted'], launch['rejected']) == (102, 82, 20)
assert not aim['runtime_connected'] and not launch['runtime_connected']
assert aim['maximum_absolute_error'] == 0 and launch['maximum_absolute_error'] == 0
assert aim['nonidentical_float_components'] == launch['nonidentical_float_components'] == 0
tests = (ROOT / 'target/weapon-aim-full-tests.log').read_text(encoding='utf-8')
clippy = (ROOT / 'target/weapon-aim-clippy.log').read_text(encoding='utf-8')
assert '210 passed; 0 failed; 0 ignored' in tests
assert 'Finished' in clippy and 'error:' not in clippy and 'warning:' not in clippy
protected = Path.home() / 'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json'
protected_sha = sha(protected.read_bytes())
assert protected_sha == '799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
report = dict(
    baseline=BASE, source_sha256=RAW_SHA, traces=206, frames=566, launch_cases=102,
    launch_accepted=82, launch_rejected=20, aim_comparison=aim, launch_comparison=launch,
    rea_methods=435, repeated_raw_exports_identical=True, effective_body_contexts=8,
    rejected_crouch_setter_reproduced_and_source_reexported=True, full_tests=210, ignored=0,
    strict_clippy=True, historical_files_unchanged=len(frozen), protected_save_sha256=protected_sha,
    protocol=35, maximum_save_format=7, production_unchanged=True, runtime_connected=False,
    physical_input_claimed=False, source_framebuffer_parity_claimed=False,
)
(ROOT / 'validation/weapon-aim-audit.json').write_text(json.dumps(report, indent=2) + '\n', encoding='utf-8')
print(json.dumps(report, indent=2))
