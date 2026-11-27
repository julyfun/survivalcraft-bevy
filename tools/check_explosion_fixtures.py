"""Verify original explosion/drop evidence, provenance, exercised branches and repeat export."""
import argparse
import gzip
import hashlib
import json
from pathlib import Path

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--compare-other', type=Path)
args = parser.parse_args()
root = Path(__file__).resolve().parents[1]
directory = root / 'tests/fixtures/explosion24'


def load(name, manifest_name, format_name):
    raw = gzip.decompress((directory / f'{name}.json.gz').read_bytes())
    manifest = json.loads((directory / manifest_name).read_bytes())
    data = json.loads(raw)
    assert data['format'] == manifest['format'] == format_name
    assert hashlib.sha256(raw).hexdigest() == manifest['sha256'], name
    if args.compare_other:
        for file in [f'{name}.json.gz', manifest_name]:
            assert (directory / file).read_bytes() == (args.compare_other / file).read_bytes(), file
    return data, manifest


static, sm = load('reference', 'manifest.json', 'EX24/1')
drops, dm = load('drops', 'drops-manifest.json', 'BD24/1')
dynamic, ym = load('dynamics', 'dynamics-manifest.json', 'ED24/1')
batch, bm = load('batch', 'batch-manifest.json', 'EQ24/1')
particles, pm = load('particles','particles-manifest.json','EP24/1')
assemblies = static['assemblies']
assert drops['assemblies'] == dynamic['assemblies'] == sm['assemblies'] == dm['assemblies'] == ym['assemblies'] == assemblies
assert batch['assemblies'] == bm['assemblies'] == assemblies
assert particles['assemblies'] == pm['assemblies']
assert all(assemblies[k]==v for k,v in pm['assemblies'].items())
assert assemblies['Survivalcraft.exe'] == '74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
for name in ['Engine.dll', 'EntitySystem.dll', 'Survivalcraft.exe']:
    assert hashlib.sha256((root / 'target/reference-runtime' / name).read_bytes()).hexdigest() == assemblies[name]
assert hashlib.sha256((root / 'assets/imported/BlocksData.txt').read_bytes()).hexdigest() == assemblies['BlocksData.txt']
for name in ['block-drops24.json', 'explosion-properties24.json']:
    data = json.loads((root / 'src/data' / name).read_bytes())
    assert data['assemblies'] == assemblies and len(data['blocks']) == 1024
properties = json.loads((root / 'src/data/explosion-properties24.json').read_bytes())['blocks']
for manifest, name in [(sm, 'explosion-properties24.json'), (dm, 'block-drops24.json')]:
    assert hashlib.sha256((root / 'src/data' / name).read_bytes()).hexdigest() == manifest['metadata_sha256']
assert properties[1]['resilience'] == 'Infinity'
assert len(static['cases']) == sm['cases'] == 42
assert len(drops['cases']) == 1024
assert len(dynamic['cases']) == ym['cases'] == 21
assert sum(len(c['frames']) for c in drops['cases']) == dm['operations'] == 104370
assert dm['mask_types'] == drops['mask_types'] == 47
assert dm['mask_data_probes'] == 47 * 262144
cases = {c['name']: c for c in static['cases']}
assert cases['chain_small']['queued']
assert cases['incendiary_wood']['post']['fires']
assert all((v & 1023) != 1 for _, _, _, v in cases['bedrock_wall']['changes'])
assert len(cases['bedrock_wall']['changes']) == 0  # indestructible wall, including original origin no-op
assert any(p['trail_data'] for c in static['cases'] for p in c['projectiles'])
assert any(p['stop'] == 1 for c in static['cases'] for p in c['projectiles'])
assert any(p['stop'] == 0 for c in static['cases'] for p in c['projectiles'])
counts = dict(bodies=0, pickables=0, existing_projectiles=0, converted_pickables=0,
              generated_debris=0, newly_ignited_bodies=0, killed_bodies=0, queued_item_explosions=0,
              conversion_trails=0)
for case in dynamic['cases']:
    before, after = case['before'], case['after']
    counts['bodies'] += len(before['bodies'])
    counts['pickables'] += len(before['pickables'])
    counts['existing_projectiles'] += len(before['projectiles'])
    counts['generated_debris'] += case['generated']
    n = len(before['projectiles']) + case['generated']
    converted = after['projectiles'][n:]
    counts['converted_pickables'] += len(converted)
    counts['conversion_trails'] += sum(p['trail'] is not None for p in converted)
    counts['queued_item_explosions'] += len(case['queued'])
    for b, a in zip(before['bodies'], after['bodies']):
        if b['invulnerable']:
            assert a['health'] == b['health'] == 1
        if b['health'] == 0:
            assert a['health'] == 0
        counts['newly_ignited_bodies'] += (a['fire'] or 0) > (b['fire'] or 0)
        counts['killed_bodies'] += b['health'] == 1 and a['health'] == 0
    for p, q in zip(after['projectiles'][:len(before['projectiles'])], before['projectiles']):
        assert p['value'] == q['value'] and p['position'] == q['position']
assert all(v > 0 for v in counts.values()), counts
assert not next(c for c in dynamic['cases'] if c['name'] == 'silent')['audio']
assert any(any(b['shaking'] > 0 for b in c['after']['bodies']) for c in dynamic['cases'])
assert len(batch['cases']) == bm['cases'] == 6
assert sum(len(c['frames']) for c in batch['cases']) == bm['updates'] == 15
bc = {c['name']: c for c in batch['cases']}
assert not bc['non_positive']['frames'][0]['active']
assert [r['cell'] for r in bc['fixed_anchor_cube']['frames'][0]['queued']] == [[5,65,0],[9,65,0],[10,65,0]]
assert not bc['silent_overlap']['frames'][0]['sound']
assert bc['mixed_sound_overlap']['frames'][0]['sound']
assert len(bc['chain_crosses_anchor']['frames']) == 3
assert all(not c['frames'][-1]['active'] and not c['frames'][-1]['queued'] for c in batch['cases'])
assert len(particles['groups'])==pm['groups']==10
pg={g['name']:g for g in particles['groups']}
assert len(pg['exhaust_pool_and_replace']['active'])==2000
assert len(pg['exhaust_pool_and_replace']['map'])>2000
assert pg['weak_replacement_candidates']['random']!=pg['exhaust_pool_and_replace']['random']
assert not pg['expire_all']['active']
assert len(pg['resurrect_keeps_inactive_alias']['inactive'])==2000
assert len(set(p[3] for p in pg['exhaust_pool_and_replace']['map']))<len(pg['exhaust_pool_and_replace']['map'])
print(json.dumps(dict(static_cases=sm['cases'], dynamic_cases=ym['cases'], dynamic_counts=counts,
                      particle_pool_groups=pm['groups'],
                      batch_cases=bm['cases'], batch_updates=bm['updates'],
                      pressure_cells=sum(len(c['pressures']) for c in static['cases']),
                      drop_operations=dm['operations'], mask_data_probes=dm['mask_data_probes'],
                      sha256=dict(static=sm['sha256'], dynamics=ym['sha256'], drops=dm['sha256']),
                      repeat_equal=bool(args.compare_other)), indent=2))
