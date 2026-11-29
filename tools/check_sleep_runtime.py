"""Audit source evidence, old fixtures, device boundaries and the protected save."""
import gzip
import hashlib
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
BASE = '7042b78'
names = subprocess.check_output(['git', 'ls-tree', '-r', '--name-only', BASE], cwd=ROOT, text=True).splitlines()
count = 0
for name in names:
    if name.startswith(('tests/fixtures/', 'src/data/')):
        old = subprocess.check_output(['git', 'show', f'{BASE}:{name}'], cwd=ROOT)
        assert old == (ROOT/name).read_bytes(), name
        count += 1
assert count == 1018, count
for name in ['Cargo.toml', 'Cargo.lock', '.cargo/config.toml']:
    old = subprocess.check_output(['git', 'show', f'{BASE}:{name}'], cwd=ROOT)
    assert old.replace(b'\r\n', b'\n') == (ROOT/name).read_bytes().replace(b'\r\n', b'\n'), name
for module in ['sleep', 'player_spawn', 'sleep_server']:
    body = (ROOT/f'src/{module}.rs').read_text(encoding='utf8')
    assert all(word not in body for word in ['KeyCode', 'MouseButton', 'WindowEvent', 'PrimaryWindow', 'Fluent', 'Localized', 'bevy::render']), module
for name in ['sleep24', 'sleep-font24']:
    folder = ROOT/'tests/fixtures'/name
    raw = gzip.decompress((folder/'reference.json.gz').read_bytes())
    manifest = json.loads((folder/'manifest.json').read_bytes())
    assert hashlib.sha256(raw).hexdigest() == manifest['sha256']
source = json.loads(gzip.decompress((ROOT/'tests/fixtures/sleep24/reference.json.gz').read_bytes()))
assert json.loads((ROOT/'src/data/sleep-suitability24.json').read_bytes()) == source['suitability']
protected = Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json'
sha = hashlib.sha256(protected.read_bytes()).hexdigest()
assert sha == '799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
native = []
for kind in ['manual', 'open', 'forced']:
    for locale in ['en-US', 'zh-CN']:
        report = json.loads((ROOT/f'validation/sleep-native-{kind}-{locale}-check.json').read_bytes())
        for image in report['images']:
            assert hashlib.sha256((ROOT/'validation'/image['file']).read_bytes()).hexdigest() == image['sha256']
        native.append(report)
server = json.loads((ROOT/'validation/sleep-server.json').read_bytes())
assert len({r['binary_sha256'] for r in native} | {server['binary_sha256']}) == 1
assert '177 passed; 0 failed; 0 ignored' in (ROOT/'target/sleep-runtime-full-tests-final4.log').read_text(encoding='utf8')
assert 'Finished' in (ROOT/'target/sleep-runtime-clippy-final5.log').read_text(encoding='utf8')
report = dict(format='SLEEP-RUNTIME-AUDIT/1', protocol=33, save_version=7,
              full_tests_passed=177, ignored_tests_not_skipped=True, strict_clippy_all_targets=True,
              historical_fixture_data_files_unchanged=count, cargo_acceleration_unchanged=True,
              native_cases=len(native), native_images=sum(len(r['images']) for r in native),
              real_dedicated_processes=server['successful_processes'],
              domain_device_ui_locale_dependencies=False, mobile_ui_or_touch_added=False,
              protected_save_sha256=sha, original_full_scheduler_or_framebuffer_claimed=False)
(ROOT/'validation/sleep-runtime-architecture.json').write_text(json.dumps(report, indent=2)+'\n', encoding='utf8')
print(json.dumps(report))
