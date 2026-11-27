"""Check original projectile evidence, provenance, branch coverage and repeat export."""
import argparse
import gzip
import hashlib
import json
from pathlib import Path

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--compare-other', type=Path)
args = parser.parse_args()
root = Path(__file__).resolve().parents[1]
directory = root / 'tests/fixtures/projectiles24'
manifest = json.loads((directory / 'manifest.json').read_bytes())
raw = gzip.decompress((directory / 'reference.json.gz').read_bytes())
data = json.loads(raw)
metadata_file = root / 'src/data/projectile-properties24.json'
metadata = json.loads(metadata_file.read_bytes())
assert data['format'] == manifest['format'] == metadata['format'] == 'PJ24/1'
assert hashlib.sha256(raw).hexdigest() == manifest['sha256']
assert hashlib.sha256(metadata_file.read_bytes()).hexdigest() == manifest['metadata_sha256']
assert data['assemblies'] == manifest['assemblies'] == metadata['assemblies']
assert data['assemblies']['Survivalcraft.exe'] == '74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
for name, expected in data['assemblies'].items():
    path = root / ('assets/imported' if name == 'BlocksData.txt' else 'target/reference-runtime') / name
    assert hashlib.sha256(path.read_bytes()).hexdigest() == expected, name
assert len(metadata['items']) == 1024 and all(len(p['power']) == 16 for p in metadata['items'])
assert len(data['cases']) == manifest['cases'] == 39
assert sum(len(c['frames']) for c in data['cases']) == manifest['frames'] == 2225
cases = {c['name']: c for c in data['cases']}
assert [p['value'] for p in cases['all_contents_air']['initial']] == list(range(1024))
assert all(len(f['items']) == 1024 for f in cases['all_contents_air']['frames'])
assert cases['arrow_sticks']['frames'][-1]['pickables'][0]['stuck'] is not None
assert cases['disintegrates_on_hit']['frames'][-1]['particle_types'] == ['BlockDebrisParticleSystem']
assert cases['tool_wears_on_stop']['frames'][-1]['pickables'][0]['value'] == 36 | (1 << 18)
assert not cases['tool_breaks_on_stop']['frames'][-1]['pickables']
assert cases['tool_breaks_on_stop']['frames'][-1]['removed_ids'] == [17]
assert cases['multiple_deferred_removals']['frames'][-1]['removed_ids'] == [17, 18]
for name in ['unloaded', 'invalid_chunk']:
    c = cases[name]
    assert all(f['items'][0]['no_chunk'] and f['items'][0]['position'] == c['initial'][0]['position'] for f in c['frames'])
    assert all(f['items'][0]['trail']['stopped'] for f in c['frames'])
    assert not c['frames'][-1]['particle_types']
for name in ['expiry', 'unloaded_expiry']:
    frames = cases[name]['frames']
    assert frames[1]['items'][0]['removed'] and not frames[2]['items']
assert cases['break_glass']['frames'][-1]['changes']
assert cases['magma_enter']['frames'][-1]['queued'][0]['pressure'] == 60
assert cases['fire_timer']['frames'][-1]['queued'][0]['pressure'] == 60
assert any((v & 1023) == 104 for *_, v in cases['incendiary_wood']['frames'][-1]['changes'])
assert cases['body_burning']['frames'][-1]['body_fire'] >= 6
assert cases['body_without_fire_component']['frames'][-1]['body_fire'] is None
assert cases['body_before_wall']['frames'][-1]['body_fire'] == 12
assert cases['wall_before_body']['frames'][-1]['body_fire'] == 0
assert len(cases['water_skip']['frames'][-1]['audio']) > 1
assert len(cases['water_cancelled_xz']['frames'][-1]['audio']) == 1
assert all(data['audio_choices'][kind] for kind in ['splash', 'sizzle'])
reloads = [f['reload'] for c in data['cases'] for f in c['frames'] if f['reload']]
assert len(reloads) == 4
for reload in reloads:
    for before, saved, after in zip(reload['before'], reload['saved'], reload['after']):
        assert before['position'] == saved['position'] == after['position']
        assert before['velocity'] == saved['velocity'] == after['velocity']
        assert not after['water'] and not after['removed'] and not after['no_chunk'] and not after['incendiary']
        assert after['angular'] == after['rotation'] == [0, 0, 0]
        assert after['stop'] == 0 and after['trail'] is None and after['last_noise'] == 0
if args.compare_other:
    for name in ['reference.json', 'reference.json.gz', 'manifest.json']:
        assert (directory / name).read_bytes() == (args.compare_other / name).read_bytes(), name
print(json.dumps(dict(cases=manifest['cases'], frames=manifest['frames'],
                      projectile_states=sum(len(f['items']) for c in data['cases'] for f in c['frames']),
                      all_contents_air=1024, reload_cases=len(reloads), reference_sha256=manifest['sha256'],
                      metadata_sha256=manifest['metadata_sha256'], repeat_equal=bool(args.compare_other)), indent=2))
