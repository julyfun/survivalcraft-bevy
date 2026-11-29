"""Audit this ranged runtime phase against frozen source/history and executable QA."""
import gzip
import hashlib
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
BASE = '0b02e76'


def git(*args, **kwargs):
    return subprocess.check_output(['git', *args], cwd=ROOT, **kwargs)


def read(name):
    return json.loads((ROOT / name).read_bytes())


def text(name):
    return (ROOT / name).read_text(encoding='utf8')


def sha(data):
    return hashlib.sha256(data).hexdigest()


rows = [row.split(b' ', 1) for row in git('ls-tree', '-r', '--format=%(objectname) %(path)', BASE).splitlines()]
frozen = [row for row in rows if row[1].startswith((b'src/data/', b'tests/fixtures/', b'validation/'))]
actual = git('hash-object', '--stdin-paths', input=b'\n'.join(name for _, name in frozen) + b'\n').splitlines()
assert len(actual) == len(frozen)
for (expected, name), current in zip(frozen, actual):
    assert expected == current, name
for name in ['Cargo.toml', 'Cargo.lock', '.cargo/config.toml', 'src/server.rs']:
    assert git('diff', BASE, '--', name) == b'', name
assert 'pub const VERSION: u32 = 36;' in text('src/protocol.rs')
assert '#[serde(skip)]\n    pub weapon:' in text('src/authority.rs')
assert '#[cfg(test)]\nmod weapon_aim;' not in text('src/main.rs')
for module in ['weapon_aim', 'weapon_server', 'ranged_combat', 'gun_smoke']:
    source = text('src/' + module + '.rs').split('#[cfg(test)]')[0]
    assert all(word not in source for word in ['KeyCode', 'MouseButton', 'WindowEvent', 'Fluent', 'AssetServer', 'std::fs']), module

aim_raw = gzip.decompress((ROOT / 'tests/fixtures/weapon-aim24/reference.json.gz').read_bytes())
assert sha(aim_raw) == 'f1837f3cc6f180648a72901a1f5e6da58bc0550b3fa023d8175048184d9923e4'
smoke_raw = gzip.decompress((ROOT / 'tests/fixtures/gun-smoke24/reference.json.gz').read_bytes())
smoke = json.loads(smoke_raw)
manifest = read('tests/fixtures/gun-smoke24/manifest.json')
assert sha(smoke_raw) == manifest['sha256'] == 'a389b676613fcc4fe79c81893ca4102ef6d1921d870573a4e0c7ebc6b8dbea17'
assert len(smoke['cases']) == 6
assert sum(len(c['frames']) for c in smoke['cases']) == 720
assert all(c['dt'] > 0 and len(c['frames']) == 120 and all(len(f['particles']) == 50 for f in c['frames']) for c in smoke['cases'])
assert sum(len(f['particles']) for c in smoke['cases'] for f in c['frames']) == 36000
for directory in ['target/gun-smoke-reference-complete', 'target/gun-smoke-reference-complete-repeat']:
    assert (ROOT / directory / 'reference.json').read_bytes() == smoke_raw
    assert read(directory + '/manifest.json') == manifest
for name in ['Survivalcraft.exe', 'Engine.dll']:
    assert smoke['assemblies'][name] == json.loads(aim_raw)['assemblies'][name]
assert read('validation/gun-smoke-source-report.json') == dict(cases=6, frames=720, particle_states=36000, float_bit_differences=0, random_differences=0)
rea = read('validation/weapon-aim-rea-evidence.json')
assert len(rea['methods']) == 435 and all(not row['truncated'] for row in rea['methods'])
assert all(a['coverage']['state'] == 'complete' and not a['selection']['unmatched_type_names'] for a in rea['artifacts'])
assert any(m['type'] == 'Game.GunSmokeParticleSystem' and m['name'] == 'Simulate' for m in rea['methods'])

authority = read('validation/ranged-authority-report.json')
hits = read('validation/ranged-hit-authority-report.json')
edges = read('validation/ranged-edge-authority-report.json')
assert len(authority) == 4 and len(hits) == 6 and len(edges) == 18
assert all(row['attacks'] == 11 and row['actual_reload'] and row['normal_creative_wear'] and row['observer_unchanged'] and row['partial_cancel_retains_arrow'] and row['timeout_blocks_until_release'] and row['short_press_processed'] and row['saved_inventory_stats'] and row['saved_gesture_absent'] and row['projectile_load_clears_owner'] and not row['post_runtime_core_writes'] for row in authority)
assert all(not row['post_runtime_core_writes'] for row in hits)
assert {row['case'] for row in edges} == {'muzzle_wall', 'water_misfire', 'powder_blind_shot', 'source_level_one_allowed', 'right_use_chest_priority', 'expired_input_lease_paused_world', 'disconnect_resume'}

binary = ROOT / 'target/dev/debug/survivalcraft-bevy-ranged-preview-v3.exe'
binary_sha = sha(binary.read_bytes())
cli = read('validation/ranged-cli-rejections.json')
assert cli['binary_sha256'] == binary_sha and len(cli['cases']) == 5
assert all(row['rejected'] and row['no_private_directory_created'] for row in cli['cases'])
assert 'This survival acceptance course does not support Creative inventory' in text('target/ranged-native/before-creative-guard/creative-rejected.log')
assert sha((ROOT / 'target/dev/debug/survivalcraft-bevy-ranged-preview.exe').read_bytes()) == '445732543ed912a3910d98f5fc43fd22eeb26514e845497a226e4741430898f9'
for mode, locale, dpi in [('Survival', 'en-US', 1), ('Creative', 'en-US', 1), ('Survival', 'zh-CN', 2), ('Creative', 'zh-CN', 2)]:
    stem = f'ranged-native-{mode}-{locale}-dpi{dpi}'
    report = read('validation/' + stem + '-check.json')
    raw = read('validation/' + stem + '.json')
    assert report['binary_sha256'] == binary_sha
    assert report['states'] == len(raw['states']) == report['ordered_save_snapshot_barriers'] == 20
    assert len(report['images']) == 13 and report['attacks'] == 11 and report['saved_inventory_and_statistics']
    assert report['no_stale_entity_commands'] and report['audio_sinks_observed'] > 0 and report['gun_smoke_drawn']
    assert report['sights_physical_projection_and_pixels_verified']
    assert not report['physical_input_claimed'] and not report['post_runtime_core_inventory_or_camera_writes']
    assert all(s['tick'] > s['snapshot_after_save'] and s['render']['ready'] for s in raw['states'])
    for im in report['images']:
        assert sha((ROOT / 'validation' / im['file']).read_bytes()) == im['sha256']
    if dpi == 2:
        old = read('target/ranged-native/before-sights-dpi-fix/' + stem + '.json')
        assert max(old['states'][1]['sights_size']) < .6 * min(raw['states'][1]['sights_size'])
for mode in ['Survival', 'Creative']:
    report = read(f'validation/ranged-server-{mode}.json')
    assert report['binary_sha256'] == binary_sha and report['protocol'] == 36 and report['save_version'] == 7
    assert report['server_processes'] == report['independent_tcp_clients'] == 2 and report['attacks'] == 11
    assert report['shared_audio_and_smoke'] and report['forged_damage_position_projectile_duration_rejected']
    assert report['actual_restart_preserves_inventory_statistics'] and report['restart_has_no_aim_or_old_effect_replay']
    assert report['loaded_projectiles_have_no_owner'] and not report['post_runtime_state_injection']
editor = read('validation/ranged-editor-regression-Survival-zh-CN-dpi2-check.json')
assert editor['binary_sha256'] == binary_sha and editor['source_states'] == 17 and editor['source_differences'] == 0
assert editor['partial_full_loaded_views_change_and_release_resets'] and editor['saved_inventory_matches_original']
assert len(editor['images']) == 11
for im in editor['images']:
    assert sha((ROOT / 'validation' / im['file']).read_bytes()) == im['sha256']

assert '214 passed; 0 failed; 0 ignored' in text('target/ranged-full-tests.log')
assert 'authority_level_clothes_jump_original_peaks_and_one_metre ... ok' in text('target/ranged-full-tests.log')
clippy = text('target/ranged-clippy.log')
assert 'Finished' in clippy and 'error:' not in clippy and 'warning:' not in clippy
language = read('validation/ranged-i18n-assets-report.json')
assert language['font_provenance_verified'] and language['differences'] == []
assert all(not row['missing_glyphs'] for row in language['locales'])
protected = Path.home() / 'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json'
protected_sha = sha(protected.read_bytes())
assert protected_sha == '799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
report = dict(baseline=BASE, protocol=36, maximum_save_format=7, binary_sha256=binary_sha,
              full_tests=214, ignored=0, strict_clippy=True, source_on_aim_traces=206,
              source_on_aim_frames=566, source_launch_cases=102, rea_methods_reused=435,
              source_smoke_frames=720, source_smoke_particle_states=36000,
              source_smoke_bit_differences=0, repeated_raw_smoke_exports_identical=True,
              authority_cases=4, hit_aggro_kill_pvp_cases=6, edge_cases=18,
              native_cases=4, native_states=80, native_images=52, native_save_snapshot_barriers=80,
              original_editor_regression_states=17, original_editor_regression_images=11,
              independent_server_processes=4, independent_tcp_clients_per_case=2,
              rejected_private_cli_cases=5, old_creative_course_guard_reproduced=True,
              high_dpi_sights_bug_reproduced_and_physical_projection_pixels_verified=True,
              post_runtime_state_injection=False, physical_input_claimed=False,
              source_framebuffer_parity_claimed=False, historical_files_unchanged=len(frozen),
              protected_save_sha256=protected_sha, cargo_acceleration_and_transport_unchanged=True,
              fire_arrow_trail_display_complete=False, full_first_third_person_animation_complete=False,
              anonymous_projectile_combat_unified=False, mobile_ui_implemented=False)
(ROOT / 'validation/ranged-runtime-audit.json').write_text(json.dumps(report, indent=2) + '\n', encoding='utf8')
print(json.dumps(report, indent=2))
