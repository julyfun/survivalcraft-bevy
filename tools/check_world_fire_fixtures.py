"""Check original world flame/audio/debris evidence, branches and independent repeat."""
import argparse,gzip,hashlib,json
from pathlib import Path
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--compare-other',type=Path);a=p.parse_args()
root=Path(__file__).resolve().parents[1];base=root/'tests/fixtures/worldfire24';hashes={}
for name in ['furnace','sound','debris','budget']:
    raw=(base/(name+'.json')).read_bytes();hashes[name]=hashlib.sha256(raw).hexdigest()
    if name!='budget':assert gzip.decompress((base/(name+'.json.gz')).read_bytes())==raw
    if a.compare_other:assert (a.compare_other/(name+'.json')).read_bytes()==raw,name
    d=json.loads(raw);assert d['assemblies']['Survivalcraft.exe']=='74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
m=json.loads((base/'manifest.json').read_bytes());assert m['furnace_sha256']==hashes['furnace'] and m['sound_sha256']==hashes['sound']
for name in ['debris','budget']:assert json.loads((base/(name+'-manifest.json')).read_bytes())['sha256']==hashes[name]
r=json.loads((base/'furnace.json').read_bytes());assert len(r['lifecycle'])==6 and len(r['frames'])==240 and len(r['draws'])==20
assert all(len(f['particles'])==10 for f in r['frames'])
assert r['lifecycle'][2]['systems'][0]['same_as_added'] and r['lifecycle'][3]['registered']==0 and not r['lifecycle'][3]['old_stopped']
assert not r['lifecycle'][4]['systems'][0]['same_as_added'] and r['lifecycle'][-1]['registered']==0
assert {d['distance'] for d in r['draws']}=={16,256} and any(d['visible'] for d in r['draws']) and any(not d['visible'] for d in r['draws'])
r=json.loads((base/'sound.json').read_bytes());assert len(r['cases'])==4 and sum(len(c['frames']) for c in r['cases'])==720
assert len(r['mix_frames'])==240 and r['mix_frames'][0]['volume']==1 and not r['mix_frames'][-1]['playing']
assert all(f['reset']==0 and 0<=f['volume']<=1 for f in r['mix_frames'])
assert all(f['volume']==0 for f in r['cases'][0]['frames']) and max(f['index'] for f in r['cases'][-1]['frames'])>50
r=json.loads((base/'debris.json').read_bytes());assert len(r['cases'])==10
assert {'slab','inside','negative_chunk','height_boundary','leaves_collide'}<={c['name'] for c in r['cases']}
assert sum(len(c['frames'])*15 for c in r['cases'])==15000
assert all(c['frames'][-1]['finished'] for c in r['cases'])
assert any(c['initial_color'][0]<255 for c in r['cases'])
r=json.loads((base/'budget.json').read_bytes());assert len(r['cases'])==4
assert [f['count'] for c in r['cases'] for f in c['frames']]==[15,15,0,0,1,1,1,1]
assert all(f['sounds']<=4 for c in r['cases'] for f in c['frames'])
print(json.dumps(dict(original_furnace_lifecycle_steps=6,draw_queries=20,furnace_particle_states=2400,sound_frames=720,mix_frames=240,burnt_debris_states=15000,budget_batches=8,repeat_equal=bool(a.compare_other),sha256=hashes),indent=2))
