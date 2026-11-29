"""Check corrected source backgrounds, unchanged authority, native transfers and old evidence."""
import gzip
import hashlib
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
BASE = '39cc9b4'
rows = subprocess.check_output(['git', 'ls-tree', '-r', '--format=%(objectname) %(path)', BASE], cwd=ROOT).splitlines()
frozen = [row.split(b' ', 1) for row in rows if row.split(b' ', 1)[1].startswith((b'tests/fixtures/', b'src/data/', b'validation/'))]
# Respect the repository's text eol=lf and binary/-text attributes. Source
# fixtures/assets and PNGs remain byte-exact; reports allow checkout CRLF.
current_hashes = subprocess.check_output(['git', 'hash-object', '--stdin-paths'],
                                        input=b'\n'.join(name for _, name in frozen) + b'\n', cwd=ROOT).splitlines()
assert len(current_hashes) == len(frozen)
for (sha, name), current in zip(frozen, current_hashes):
    assert current == sha, name
changed = subprocess.check_output(['git', 'diff', BASE, '--name-only', '--', 'src', 'Cargo.toml', 'Cargo.lock', '.cargo'], cwd=ROOT).decode().splitlines()
allowed = ['src/chest_ui.rs', 'src/clothing_ui.rs', 'src/creative_ui.rs', 'src/inventory_skin.rs', 'src/inventory_ui.rs',
           'src/main.rs', 'src/data/inventory-panel24.json', 'src/inventory_panel_parity.rs']
assert set(changed) <= set(allowed), changed
for name in allowed[:3] + ['src/inventory_ui.rs']:
    assert 'Skin("panel")' not in (ROOT / name).read_text(encoding='utf8'), name
fixture = ROOT / 'tests/fixtures/inventory-panel24'
raw = gzip.decompress((fixture / 'reference.json.gz').read_bytes())
manifest = json.loads((fixture / 'manifest.json').read_bytes())
assert hashlib.sha256(raw).hexdigest() == manifest['sha256']
assert manifest['panels'] == 6 and manifest['vertices'] == 2160
first, repeat = ROOT / 'target/inventory-panel-reference', ROOT / 'target/inventory-panel-reference-repeat'
for name in ['reference.json', 'reference.json.gz', 'manifest.json', 'shapes.json']:
    assert (first / name).read_bytes() == (repeat / name).read_bytes(), name
assert raw == (first / 'reference.json').read_bytes()
assert (ROOT / 'src/data/inventory-panel24.json').read_bytes() == (first / 'shapes.json').read_bytes()
source = json.loads((ROOT / 'validation/inventory-panel-source-report.json').read_bytes())
assert source['actual_xml_loaded_panels'] == 6 and source['differences'] == 0 and source['historical_transparent_center_reproduced']
rea = json.loads((ROOT / 'validation/inventory-panel-rea-evidence.json').read_bytes())
assert len(rea['methods']) == 125 and all(m['status'] == 'present' and not m['truncated'] for m in rea['methods'])
native = json.loads((ROOT / 'validation/inventory-panel-native-report.json').read_bytes())
assert native['native_processes'] == 8 and native['images'] == 24 and native['historical_reports_restored']
for case in native['cases']:
    assert case['ordinary_transfer_and_save_checked']
    for image in case['images']:
        assert image['maximum_rgb_error'] <= 1 and image['background_samples'] >= 100
        assert hashlib.sha256((ROOT / 'validation' / image['file']).read_bytes()).hexdigest() == image['sha256']
assert '189 passed; 0 failed; 0 ignored' in (ROOT / 'target/inventory-panel-full-tests.log').read_text(encoding='utf8')
assert 'Finished' in (ROOT / 'target/inventory-panel-clippy.log').read_text(encoding='utf8')
protected = Path.home() / 'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json'
protected_sha = hashlib.sha256(protected.read_bytes()).hexdigest()
assert protected_sha == '799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
report = dict(baseline=BASE, protocol=34, maximum_save_format=7, historical_files_unchanged=len(frozen),
              authority_and_transport_unchanged=True, source_panels=6, source_vertices=2160,
              complete_rea_methods=125, differences=0, native_processes=8, native_images=24,
              full_tests=189, ignored=0, strict_clippy=True, physical_input_claimed=False,
              original_framebuffer_compared=False, protected_save_sha256=protected_sha, binary_sha256=native['binary_sha256'])
(ROOT / 'validation/inventory-panel-audit.json').write_text(json.dumps(report, indent=2) + '\n', encoding='utf8')
print(json.dumps(report, indent=2))
