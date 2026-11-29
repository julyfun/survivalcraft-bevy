"""Audit electrical source evidence, production QA and frozen preceding phases."""
import gzip
import hashlib
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
BASE = 'b6e9f84'


def git(*args, **kwargs):
    return subprocess.check_output(['git', *args], cwd=ROOT, **kwargs)


def read(path):
    return json.loads((ROOT / path).read_bytes())


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


rows = [r.split(b' ', 1) for r in git('ls-tree', '-r', '--format=%(objectname) %(path)', BASE).splitlines()]
frozen = [(h, p) for h, p in rows if p.startswith((b'src/data/', b'tests/fixtures/', b'validation/'))]
actual = git('hash-object', '--stdin-paths', input=b'\n'.join(p for _, p in frozen)+b'\n').splitlines()
assert len(actual) == len(frozen)
for (expected, name), current in zip(frozen, actual):
    assert expected == current, name
for name in ['Cargo.toml', 'Cargo.lock', '.cargo/config.toml', 'src/server.rs', 'src/protocol.rs']:
    assert git('diff', BASE, '--', name) == b'', name
protected = Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json'
assert sha(protected.read_bytes()) == '799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
for fixture, exports in [
    ('electricity24', ['electricity-reference-complete', 'electricity-reference-repeat']),
    ('electric-shapes24', ['electric-shapes-support-complete', 'electric-shapes-support-repeat']),
]:
    raw = gzip.decompress((ROOT/'tests/fixtures'/fixture/'reference.json.gz').read_bytes())
    manifest = read(f'tests/fixtures/{fixture}/manifest.json')
    assert sha(raw) == manifest['sha256']
    for export in exports:
        assert (ROOT/'target'/export/'reference.json').read_bytes() == raw
        assert read(f'target/{export}/manifest.json') == manifest
    doc = json.loads(raw)
    assert doc['assemblies']['Survivalcraft.exe'] == '74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
    assert doc['assemblies']['Engine.dll'] == '785a029edade565db29ad1aa6044cdb04674943c4dfdbf437d7ab2c0e7919fcc'
for name,fixture in [('electricity24.bin','electricity24'), ('electric-shapes24.json','electric-shapes24')]:
    manifest = read(f'src/data/{name}.manifest.json')
    assert manifest['source_sha256'] == read(f'tests/fixtures/{fixture}/manifest.json')['sha256']
    raw = (ROOT/f'src/data/{name}.gz').read_bytes()
    assert sha(raw) == manifest['gzip_sha256']
    assert sha(gzip.decompress(raw)) == manifest['packed_sha256']
for name in ['electricity-table-source-report', 'electricity-source-report', 'electricity-geometry-source-report']:
    assert read(f'validation/{name}.json')['differences'] == 0
assert read('validation/electricity-button-source-report.json')['queue_voltage_and_pressed_differences'] == 0
rea = read('validation/electricity-rea-evidence.json')
assert all(not m['truncated'] for m in rea['methods'])
assert all(a['coverage']['state'] == 'complete' and not a['selection']['unmatched_type_names'] for a in rea['artifacts'])
for name, count in [('authority', 4), ('button', 2), ('wire', 4), ('battery', 2), ('partial-wire', 4)]:
    reports = read(f'validation/electricity-{name}-report.json')
    assert len(reports) == count
    assert all(not r['post_runtime_state_injection'] for r in reports)
assert all(r['settled_evaluations'] == 0 for r in read('validation/electricity-authority-report.json'))
for module in ['electricity', 'electric_server']:
    source = (ROOT/f'src/{module}.rs').read_text(encoding='utf8').split('#[cfg(test)]\nmod tests;')[0]
    assert all(w not in source for w in ['KeyCode', 'MouseButton', 'WindowEvent', 'Fluent', 'AssetServer']), module
assert 'electricity::State' not in (ROOT/'src/client.rs').read_text(encoding='utf8')
binary = ROOT/'target/dev/debug/survivalcraft-bevy-electricity-preview.exe'
binary_sha = sha(binary.read_bytes())
cli = read('validation/electricity-cli-rejections.json')
assert cli['binary_sha256'] == binary_sha and len(cli['cases']) == 5
assert all(c['rejected'] and c['no_private_directory_created'] for c in cli['cases'])
images = []
for mode in ['Survival', 'Creative']:
    server = read(f'validation/electricity-server-{mode}.json')
    assert server['binary_sha256'] == binary_sha
    assert server['protocol'] == 36 and server['save_version'] == 7
    assert server['server_processes'] == server['independent_tcp_clients'] == 2
    assert server['actual_restart_rebuilds_graph'] and server['no_click_replay'] and server['preserved_inventory']
    assert server['post_restart_switch_off_on']
    native = read(f'validation/electricity-native-{mode}.json')
    assert read(f'validation/electricity-native-{mode}-check.json')['binary_sha256'] == binary_sha
    assert native['normal_mouse_adapter'] and not native['physical_input_claimed'] and not native['post_runtime_authority_or_camera_writes']
    assert [s['intensity'] for s in native['states']] == [0, 15, 0]
    assert [s['point_lights'] for s in native['states']] == [0, 1, 0]
    assert all(s['render']['ready'] and s['tick'] > s['snapshot_after_save'] for s in native['states'])
    assert all(s['inventory'] == native['states'][0]['inventory'] for s in native['states'])
    for state in native['states']:
        path = ROOT/'validation'/state['image']
        assert path.read_bytes().startswith(b'\x89PNG\r\n\x1a\n')
        images.append(dict(file=state['image'], sha256=sha(path.read_bytes())))
full = (ROOT/'target/electricity-final-tests.log').read_text(encoding='utf8')
assert '223 passed; 0 failed; 0 ignored' in full
clippy = (ROOT/'target/electricity-clippy.log').read_text(encoding='utf8')
assert 'Finished' in clippy and 'error:' not in clippy
report = dict(base=BASE, frozen_files=len(frozen), protected_save_unchanged=True,
    protocol=36, max_save_version=7, binary_sha256=binary_sha,
    authority_cases=16, native_states=6, independent_server_processes=4,
    source_differences=0, tests=223, images=images,
    mechanisms_first=True, complete_electricity_or_visual_parity_claimed=False)
(ROOT/'validation/electricity-runtime-audit.json').write_text(json.dumps(report, indent=2)+'\n', encoding='utf8')
print(json.dumps(report))
