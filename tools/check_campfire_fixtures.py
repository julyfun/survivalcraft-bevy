"""Verify source campfire evidence, runtime assets, branch coverage and repeat exports."""
import argparse, gzip, hashlib, json
from pathlib import Path
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--compare-other',type=Path)
a=p.parse_args();root=Path(__file__).resolve().parents[1];base=root/'tests/fixtures/campfire24'
hashes={}
for name in ['reference.json','particles.json','presentation.json','impacts.json']:
    raw=(base/name).read_bytes();hashes[name]=hashlib.sha256(raw).hexdigest()
    if name in ('reference.json','particles.json'): assert gzip.decompress((base/(name+'.gz')).read_bytes())==raw
    if a.compare_other: assert (a.compare_other/name).read_bytes()==raw, name
r=json.loads((base/'reference.json').read_bytes());c={c['name']:c for c in r['cases']}
assert r['assemblies']['Survivalcraft.exe']=='74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
assert len(c)==11 and len(r['fuels'])==1024
assert c['dry_burns_to_ashes']['frames'][-1]['cells'][0][3]==209
assert c['rain_exposed']['frames'][-1]['cells'][0][3]==209
assert c['snow_exposed']['frames'][-1]['cells'][0][3]==209
assert c['rain_roof']['frames'][-1]['cells'][0][3]>>14==2
assert c['support_removed']['frames'][-1]['cells'][0][3]==0
assert c['discard']['frames'][-1]['cells'][0][3]==209 and c['discard']['frames'][-1]['systems']==[]
assert not c['extinguished']['frames'][1]['result']
assert [f['value'] for f in r['fuels'] if f['coolant']]==[61,62,85]
assert any(f['explosions'] for f in r['fuels'])
assert any(f['result'] and f['next']==209+(3<<14) for f in r['fuels'])  # successful stochastic zero-step fuel
assert json.loads((root/'src/data/campfire24.json').read_bytes())==[{k:f[k] for k in ('transparent','coolant')} for f in r['fuels']]
s=json.loads((base/'presentation.json').read_bytes());assert len(s['variants'])==16
assert (root/'src/data/campfire-shapes24.json').read_bytes()==(base/'presentation.json').read_bytes()
assert s['variants'][0]['light']==0 and s['variants'][0]['heat']==0 and not s['variants'][0]['avoid']
assert all(v['placement']==209+(3<<14) for v in s['variants'])
assert all(v['light']==min(8+i//2,15) and v['heat']==1 and v['avoid'] for i,v in enumerate(s['variants']) if i)
assert all(v['boxes'][0][0]==v['boxes'][0][2]==0 and v['boxes'][0][3]==v['boxes'][0][5]==1 for v in s['variants'])
t=json.loads((base/'particles.json').read_bytes());assert len(t['cases'])==3
assert all(len(c['frames'])==240 and all(len(f['particles'])==10 for f in c['frames']) for c in t['cases'])
assert all(any(not f['visible'] and f['age']<2 and any(p['active'] for p in f['particles']) for f in c['frames']) for c in t['cases'])
assert all(c['frames'][-1]['finished'] for c in t['cases'])
manifest=json.loads((base/'manifest.json').read_bytes());assert manifest['sha256']==hashes['reference.json']
manifest=json.loads((base/'presentation-manifest.json').read_bytes());assert manifest['shape_sha256']==hashes['presentation.json'] and manifest['particles_sha256']==hashes['particles.json']
impacts=json.loads((base/'impacts.json').read_bytes());assert len(impacts['cases'])==192
assert all(f['removed_after'] and f['next']==209+(f['data']<<14) for f in impacts['cases'] if f['removed_before'])
assert any(f['kind']=='Pickable' and f['count']==2 and f['value']==9 and f['next']>>14==11 for f in impacts['cases'])
assert json.loads((base/'impacts-manifest.json').read_bytes())['sha256']==hashes['impacts.json']
print(json.dumps(dict(cases=len(c),snapshots=sum(len(c['frames']) for c in r['cases']),fuel_probes=1024,shapes=16,particle_states=7200,repeat_equal=bool(a.compare_other),sha256=hashes),indent=2))
