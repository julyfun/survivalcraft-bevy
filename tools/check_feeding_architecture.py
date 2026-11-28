"""Current live feeding gate; the older food-reference gate describes its staged commit."""
import hashlib
import json
from pathlib import Path
import re
import subprocess
from protocol_version import VERSION

ROOT = Path(__file__).resolve().parents[1]
BASE = '434524b'


def read(path):
    return json.loads((ROOT/path).read_bytes())


def old(path):
    return subprocess.check_output(['git', 'show', f'{BASE}:{path}'], cwd=ROOT).replace(b'\r\n', b'\n')


assert VERSION == 32
protocol = (ROOT/'src/protocol.rs').read_text(encoding='utf8')
previous = old('src/protocol.rs').decode()
removed = protocol.replace('VERSION: u32 = 32', 'VERSION: u32 = 31')
removed = removed.replace('    #[serde(default, skip_serializing_if = "Option::is_none")]\n    pub sickness: Option<crate::sickness::View>,\n', '')
removed = removed.replace('    PhysiologyNotice(crate::sickness::Notice),\n', '')
assert removed == previous, 'Unexpected command or input protocol change'
unchanged = ['src/server.rs', 'src/wire.rs', 'src/inventory.rs', 'src/world_rules.rs',
             'src/clothing_server.rs', 'src/metabolism.rs']
for path in unchanged:
    assert (ROOT/path).read_bytes().replace(b'\r\n', b'\n') == old(path), path
for path in ['src/food.rs', 'src/sickness.rs', 'src/sickness_server.rs', 'src/feeding_audio.rs']:
    text = (ROOT/path).read_text(encoding='utf8')
    for token in ['KeyCode', 'MouseButton', 'WindowEvent', 'PrimaryWindow', 'UiScale',
                  'ImageNode', 'TouchInput', 'AudioPlayer', 'AssetServer']:
        assert token not in text, (path, token)
capture = (ROOT/'src/feeding_capture.rs').read_text(encoding='utf8')
assert 'Res<Session>' in capture and 'ResMut<Session>' not in capture
assert not re.search(r'authority::Core|runtime\.core|camera\.translation\s*=|game\.(inventory|food|health)\s*=', capture)
assert '&& icons.image(current.value).is_some()' in capture, 'Capture must await the returned icon'
authority = (ROOT/'src/authority.rs').read_text(encoding='utf8')
assert authority.index('if a.view.health <= 0.') < authority.index('return self.clothing_move(')
assert 'b.nutrition' not in authority and 'pub food_statistics:' in authority
main = (ROOT/'src/main.rs').read_text(encoding='utf8')
assert '\nmod food;' in main and '#[cfg(test)]\nmod food;' not in main
assert '#[cfg(test)]\nmod food_parity;' in main

historical = set(subprocess.check_output(['git', 'ls-tree', '-r', '--name-only', BASE,
                                          'tests/fixtures', 'src/data'], cwd=ROOT).decode().splitlines())
changed = set(subprocess.check_output(['git', 'diff', '--name-only', BASE, '--',
                                      'tests/fixtures', 'src/data'], cwd=ROOT).decode().splitlines())
assert not historical.intersection(changed), sorted(historical.intersection(changed))
manifest = read('tests/fixtures/sickness24/manifest.json')
for row in manifest['files']:
    data = (ROOT/row['file']).read_bytes()
    assert len(data) == row['bytes'] and hashlib.sha256(data).hexdigest() == row['sha256']
    assert data == (ROOT/row['repeat']).read_bytes()
rea = read('validation/sickness-rea-evidence.json')
assert len(rea['methods']) == 179
assert all(m['status'] == 'present' and m['truncated'] == 0 for m in rea['methods'])
source = read('validation/sickness-source-report.json')
assert source['frames'] == 9605 and source['traces'] == 16 and source['scalar_and_random_differences'] == 0
audio = read('validation/feeding-audio-source-report.json')
assert audio['actual_source_calls'] == 15 and audio['queue_and_clip_random_differences'] == 0
food = read('validation/food-source-report.json')
assert food['total_calls'] == 543 and food['scalar_and_random_differences'] == 0
for row in read('tests/fixtures/food24/manifest.json')['files']:
    assert hashlib.sha256((ROOT/row['file']).read_bytes()).hexdigest() == row['sha256']
assert len(read('validation/feeding-authority-report.json')['cases']) == 14
server = read('validation/feeding-server-probe.json')
assert server['real_server_processes'] == 14 and len(server['cases']) == 7
native = [read(f'validation/feeding-native-{lang}-dpi{dpi}-report.json')
          for lang, dpi in [('en-US', 1), ('en-US', 2), ('zh-CN', 1)]]
assert [len(r['cases']) for r in native] == [7, 1, 1]
assert all(r['binary_sha256'] == server['binary_sha256'] for r in native)
assert all(c['portrait_has_transparent_background'] for r in native for c in r['cases'])
images = set()
for r in native:
    for c in r['cases']:
        raw = read(f"validation/feeding-ui-{c['kind']}-{c['locale']}-dpi{c['dpi']:g}.json")
        assert raw['states'][1]['drag']['visual_alignment_error'] < 1
        images.update(raw['images'].values())
review = read('validation/feeding-visual-review.json')
assert review['binary_sha256'] == server['binary_sha256']
assert set(review['reviewed_window_images']) == images and len(images) == 27
for name, sha in review['image_sha256'].items():
    assert hashlib.sha256((ROOT/'validation'/name).read_bytes()).hexdigest() == sha
tests = (ROOT/'target/feeding-full-tests-inclusive.log').read_text(encoding='utf8', errors='replace')
assert '153 passed; 0 failed; 0 ignored' in tests
clippy = (ROOT/'target/feeding-clippy-final.log').read_text(encoding='utf8', errors='replace')
assert 'Finished' in clippy and 'error:' not in clippy
save = Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json'
assert hashlib.sha256(save.read_bytes()).hexdigest() == '799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
report = dict(baseline=BASE, protocol=VERSION, input_intents_and_client_messages_unchanged=True,
              unchanged_paths=unchanged, authoritative_food_disease_inventory_statistics_audio=True,
              domain_device_UI_and_language_independent=True, capture_replica_read_only=True,
              historical_source_fixture_and_data_paths_unchanged=len(historical),
              independently_reexported_identical=manifest['files'], REA_complete_anchors=179,
              source_food_calls=543, source_sickness_frames=9605, source_audio_calls=15,
              full_tests=dict(passed=153, failed=0, ignored=0), strict_clippy=True,
              real_server_processes=14, native_cases=9, native_window_images=27,
              native_portrait_images=9, binary_sha256=server['binary_sha256'],
              ordinary_save_hash_unchanged=True, mobile_touch_UI_implemented=False,
              physical_input_original_framebuffer_or_puke_geometry_claimed=False)
(ROOT/'validation/feeding-architecture-report.json').write_text(json.dumps(report, indent=2)+'\n', encoding='utf8')
print(json.dumps(report, indent=2))
