"""Verify actual original fire captures, source digests, branches and independent repeat."""
import argparse
import hashlib
import json
from pathlib import Path

p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--compare-other',type=Path)
args=p.parse_args()
root=Path(__file__).resolve().parents[1]
base=root/'tests/fixtures/fire24'
metadata=json.loads((root/'src/data/explosion-properties24.json').read_bytes())
reports=[]
for name,manifest in [('reference.json','manifest.json'),('geometry.json','geometry-manifest.json')]:
    raw=(base/name).read_bytes();data=json.loads(raw);m=json.loads((base/manifest).read_bytes())
    assert hashlib.sha256(raw).hexdigest()==m['sha256']
    assert data['assemblies']==m['assemblies']==metadata['assemblies']
    assert m['assemblies']['Survivalcraft.exe']=='74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
    assert hashlib.sha256((root/'assets/imported/BlocksData.txt').read_bytes()).hexdigest()==m['assemblies']['BlocksData.txt']
    assert len(data['cases'])==m['cases']
    if args.compare_other:
        for file in [name,manifest]+(['reference.json.gz'] if name=='reference.json' else []):
            assert (base/file).read_bytes()==(args.compare_other/file).read_bytes(),file
    reports.append(m)
r=json.loads((base/'reference.json').read_bytes());cases={c['name']:c for c in r['cases']}
assert len(r['probabilities'])==55
assert sum(c['ticks'] for c in r['cases'])==reports[0]['ticks']
assert sum(len(c['frames']) for c in r['cases'])==reports[0]['snapshots']
assert cases['empty']['frames'][-1]['random']==cases['empty']['frames'][0]['random']
for name in ['wood_normal','wood_weak','wood_faces','floor_burning','wood_leaves']:
    assert cases[name]['frames'][0]['cells'] and not cases[name]['frames'][-1]['cells'],name
assert cases['256_fires_scan_cap_50']['frames'][1]['index']==50
assert len(cases['256_fires_scan_cap_50']['frames'][1]['copy'])==256
assert any(f['burn'] for c in r['cases'] for f in c['frames'])
assert any(f['expand'] for c in r['cases'] for f in c['frames'])
assert any(len(f['fires'])>len(c['frames'][0]['fires']) for c in r['cases'] for f in c['frames'])
g=json.loads((base/'geometry.json').read_bytes())
assert len(g['cases'])==96 and {c['data'] for c in g['cases']}==set(range(16))
assert all(not f['indices'] or len(f['indices'])==12 for c in g['cases'] for f in c['faces'])
assert {len(c['faces']) for c in g['cases']}=={1,2,3,4}
atlas=json.loads((base/'atlas.json').read_bytes());am=json.loads((base/'atlas-manifest.json').read_bytes())
assert hashlib.sha256((base/'atlas.json').read_bytes()).hexdigest()==am['sha256']
assert len(atlas['frames'])==am['frames']==240 and am['particle_states']==48000
assert all(len(f['particles'])==200 for f in atlas['frames'])
assert hashlib.sha256((root/'assets/imported/Textures/FireParticle.png').read_bytes()).hexdigest()==am['texture_sha256']
assert atlas['assemblies']==am['assemblies']=={k:v for k,v in metadata['assemblies'].items() if k!='BlocksData.txt'}
assert any(p['active'] and p['ttl_nan'] for f in atlas['frames'] for p in f['particles'])
if args.compare_other:
    for file in ['atlas.json','atlas.json.gz','atlas-manifest.json']:
        assert (base/file).read_bytes()==(args.compare_other/file).read_bytes(),file
print(json.dumps(dict(cases=reports[0]['cases'],ticks=reports[0]['ticks'],snapshots=reports[0]['snapshots'],geometry_cases=reports[1]['cases'],atlas_frames=am['frames'],atlas_particle_states=am['particle_states'],repeat_equal=bool(args.compare_other),sha256=[r['sha256'] for r in reports]+[am['sha256']]),indent=2))
