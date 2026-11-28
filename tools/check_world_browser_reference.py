"""Check original world-form execution and the explicitly staged launcher scope."""
import hashlib
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
BASE = '2596d46'


def read(path):
    return json.loads((ROOT/path).read_bytes())


def old(path):
    return subprocess.check_output(['git', 'show', f'{BASE}:{path}'], cwd=ROOT).replace(b'\r\n', b'\n')


manifest = read('tests/fixtures/worldbrowser24/manifest.json')
data = (ROOT/manifest['file']).read_bytes()
assert len(data) == manifest['bytes'] and hashlib.sha256(data).hexdigest() == manifest['sha256']
assert data == (ROOT/manifest['repeat']).read_bytes()
assert data == (ROOT/'target/world-browser-reference-final/reference.json').read_bytes()
source = json.loads(data)
assert source['new_modes'] == [0, 2, 3, 1, 4]
assert source['edit_modes'] == [0, 2, 3, 1, 4, 5]
assert source['new_world_names_count'] == 1487
assert hashlib.sha256((ROOT/'assets/imported/NewWorldNames.txt').read_bytes()).hexdigest() == source['new_world_names_sha256']
for name, sha in source['assemblies'].items():
    assert hashlib.sha256((ROOT/'target/reference-runtime'/name).read_bytes()).hexdigest() == sha, name
for key, count in [('new_cases', 260), ('modify_cases', 180), ('resets', 48),
                   ('field_cases', 27), ('generated_names', 64), ('options_returns', 2),
                   ('starting_clicks', 12), ('play_clicks', 5)]:
    assert len(source[key]) == count, key
assert all(p['hresult'] == -2147009196 and not p['private_directory_created'] for p in source['play_clicks'])
rea = read('validation/world-browser-rea-evidence.json')
assert len(rea['methods']) == 193
assert all(m['status'] == 'present' and m['truncated'] == 0 for m in rea['methods'])
assert all(a['coverage']['state'] == 'complete' and not a['selection']['unmatched_type_names'] for a in rea['artifacts'])
report = read('validation/world-browser-source-report.json')
assert report['differences'] == 0 and not report['live_launcher_integration']
assert not report['successful_original_world_file_create_or_seed_conversion_execution']
main = (ROOT/'src/main.rs').read_text(encoding='utf8')
block = ('// Source screen/settings replay precedes the live world-lifecycle integration.\n'
         '#[cfg(test)]\nmod world_browser;\n#[cfg(test)]\nmod world_browser_parity;\n')
assert block in main and main.replace(block, '').encode() == old('src/main.rs')
runtime_paths = ['src/authority.rs', 'src/server.rs', 'src/client.rs', 'src/protocol.rs',
                 'src/wire.rs', 'src/world_rules.rs', 'src/ui.rs', 'src/inventory.rs',
                 'src/render.rs', 'Cargo.toml', 'Cargo.lock', '.cargo/config.toml']
for path in runtime_paths:
    assert (ROOT/path).read_bytes().replace(b'\r\n', b'\n') == old(path), path
port = (ROOT/'src/world_browser.rs').read_text(encoding='utf8')
for token in ['WindowEvent', 'KeyCode', 'MouseButton', 'PrimaryWindow', 'UiScale',
              'ImageNode', 'TouchInput', 'AudioPlayer', 'AssetServer', 'std::fs']:
    assert token not in port, token
historical = set(subprocess.check_output(['git', 'ls-tree', '-r', '--name-only', BASE,
                                          'tests/fixtures', 'src/data'], cwd=ROOT).decode().splitlines())
changed = set(subprocess.check_output(['git', 'diff', '--name-only', BASE, '--',
                                      'tests/fixtures', 'src/data'], cwd=ROOT).decode().splitlines())
assert not historical.intersection(changed), sorted(historical.intersection(changed))
tests = (ROOT/'target/world-browser-source-tests.log').read_text(encoding='utf8', errors='replace')
assert '1 passed; 0 failed; 0 ignored' in tests and '153 filtered out' in tests
clippy = (ROOT/'target/world-browser-clippy.log').read_text(encoding='utf8', errors='replace')
assert 'Finished' in clippy and 'error:' not in clippy
save = Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json'
save_sha = hashlib.sha256(save.read_bytes()).hexdigest()
assert save_sha == '799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
audit = dict(baseline=BASE, protocol=32, source_fixture_sha256=manifest['sha256'],
             independently_reexported_identical=True, original_new_and_modify_frames=440,
             original_enters=66, original_starting_clicks=12, original_reset_calls=48,
             original_field_comparisons=27, original_setup_players_prefixes=5,
             successful_original_file_creation_or_seed_conversion_execution=False,
             original_UWP_file_creation_blocked_by_package_identity=True,
             REA_complete_anchors=193, targeted_test=dict(passed=1, failed=0, ignored=0, filtered_out=153),
             strict_clippy=True, historical_fixture_and_data_paths_unchanged=len(historical),
             live_paths_unchanged=runtime_paths, live_launcher_integration=False,
             native_TCP_world_menu_acceptance_claimed=False, mobile_UI_or_touch_implemented=False,
             ordinary_save_sha256=save_sha)
(ROOT/'validation/world-browser-reference-audit.json').write_text(json.dumps(audit, indent=2)+'\n', encoding='utf8')
print(json.dumps(audit, indent=2))
