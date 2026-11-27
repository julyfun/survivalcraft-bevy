"""Audit original clothing captures, runtime assets and independent repeat exports."""
import argparse
import gzip
import hashlib
import json
from pathlib import Path

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--compare-other', type=Path)
args = parser.parse_args()
root = Path(__file__).resolve().parents[1]
base = root / 'tests/fixtures/clothing24'
docs, hashes = {}, {}
for name, manifest in [('reference', 'manifest'), ('dynamics', 'dynamics-manifest'),
                       ('geometry', 'geometry-manifest'), ('transfers', 'transfers-manifest')]:
    raw = (base / (name + '.json')).read_bytes()
    assert gzip.decompress((base / (name + '.json.gz')).read_bytes()) == raw
    digest = hashlib.sha256(raw).hexdigest()
    assert json.loads((base / (manifest + '.json')).read_bytes())['sha256'] == digest
    if args.compare_other:
        assert (args.compare_other / (name + '.json')).read_bytes() == raw, name
    doc = json.loads(raw)
    assert doc['assemblies']['Survivalcraft.exe'] == '74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
    for name_asset, expected in doc['assemblies'].items():
        asset = root / 'assets/imported' / name_asset
        if asset.is_file():
            assert hashlib.sha256(asset.read_bytes()).hexdigest() == expected, name_asset
    docs[name], hashes[name] = doc, digest

r, d, g, t = (docs[n] for n in ['reference', 'dynamics', 'geometry', 'transfers'])
assert len(r['metadata']) == 38 and len(r['nutrition']) == 1024
assert sum(len(c['frames']) for c in r['cases']) == 2836
assert sum(map(len, r['starter']['layers'])) == 6
runtime = json.loads((root / 'src/data/clothing24.json').read_bytes())
assert runtime == dict(metadata=r['metadata'], nutrition=r['nutrition'], starter=r['starter']['layers'])
assert len(d['armor']) == 78 and sum(len(c['frames']) for c in d['armor']) == 4780
assert len(d['wear']) == 16 and sum(len(c['frames']) for c in d['wear']) == 19216
assert all(c['dt'] == 0.5 for c in d['wear'])
assert {c['wet'] for c in d['wear']} == {0, 1}
wear_debris = sum(c['frames'][-1]['state']['particles'] for c in d['wear'])
drops = sum(len(c['frames'][-1]['state']['drops']) for c in d['wear'])
armor_debris = sum(c['frames'][-1]['state']['particles'] for c in d['armor'])
assert (wear_debris, drops, armor_debris) == (8, 44, 25)
assert d['wear'][0]['frames'][-1]['state']['random'] != d['wear'][4]['frames'][-1]['state']['random']
assert all(c['frames'][-1]['state']['particles'] == 0 for c in d['wear'] if c['mode'] == 'Creative')
assert len(g['models']) == 2 and len(g['fabric']) == 16
assert sum(len(m['vertices']) for m in g['models']) == 2680
assert sum(len(m['indices']) for m in g['models']) == 990
for model in g['models']:
    assert all(len(v) == 8 for v in model['vertices'])
    assert all(0 <= i < len(model['vertices']) for i in model['indices'])
assert (root / 'src/data/clothing-geometry24.json.gz').read_bytes() == (base / 'geometry.json.gz').read_bytes()
assert len(t['frames']) == 1210 and sum(f['result'] for f in t['frames']) == 327
# These real widget calls cover empty drag acceptance and empty-source undressing.
assert t['frames'][10]['result'] and t['frames'][28]['result']
assert t['frames'][28]['bag'][23][1] == 1
print(json.dumps(dict(garments=38, inventory_operations=2836, armor_queries=4780,
                     wear_frames=19216, transfer_operations=1210, transfers_accepted=327,
                     wear_debris=wear_debris, armor_debris=armor_debris, ejected_garments=drops,
                     static_models=2, vertices=2680, indices=990,
                     repeat_equal=bool(args.compare_other), sha256=hashes), indent=2))
