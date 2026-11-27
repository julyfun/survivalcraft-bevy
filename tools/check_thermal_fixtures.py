"""Verify original thermal/gauge fixtures, hashes, runtime metadata and repeat exports."""
import argparse
import gzip
import hashlib
import json
from pathlib import Path

p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--compare-other',type=Path)
a=p.parse_args()
root=Path(__file__).resolve().parents[1]
base=root/'tests/fixtures/thermal24'
hashes={}
for name,manifest in [('reference','manifest'),('meters','meters-manifest'),('geometry','geometry-manifest')]:
    raw=(base/(name+'.json')).read_bytes()
    assert gzip.decompress((base/(name+'.json.gz')).read_bytes())==raw
    digest=hashlib.sha256(raw).hexdigest()
    assert json.loads((base/(manifest+'.json')).read_bytes())['sha256']==digest
    if a.compare_other:
        assert (a.compare_other/(name+'.json')).read_bytes()==raw,name
    d=json.loads(raw)
    assert d['assemblies']['Survivalcraft.exe']=='74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
    for asset,value in d['assemblies'].items():
        candidate=root/'assets/imported'/asset
        if candidate.is_file():assert hashlib.sha256(candidate.read_bytes()).hexdigest()==value,asset
    hashes[name]=digest
r=json.loads((base/'reference.json').read_bytes())
assert len(r['cases'])==32 and sum(len(c['queries']) for c in r['cases'])==192
assert len(r['properties'])==1024 and len(r['altitude'])==277 and len(r['sky_frames'])==481
assert {f['value'] for f in r['sky_frames']}>={0,1}
assert any(len(q['queue'])>=4090 for c in r['cases'] for q in c['queries'])
assert {'door_closed','door_open','no_chunks','one_chunk_missing_neighbors','winter_room','opaque_heat_screen','glass_heat_screen'}<={c['name'] for c in r['cases']}
for c in r['cases']:assert all(len(b)==7 for b in c['boxes'])
assert json.loads((root/'src/data/thermal24.json').read_bytes())==r['properties']
m=json.loads((base/'meters.json').read_bytes())
assert [c['count'] for c in m['cases']]==[0,1,2,3,4,5,8,17]
assert sum(len(c['frames']) for c in m['cases'])==1184
assert all(c['frames'][-1]['meter0']==0 for c in m['cases'])
assert m['cases'][-1]['frames'][-1]['readings']==[[16,65,0,6]]
g=json.loads((base/'geometry.json').read_bytes())
assert len(g['cases'])==84 and [p['value'] for p in g['placements']]==[120,16504,32888,49272,0,0]
assert all(len(c['vertices'])==76 and len(c['indices'])==270 for c in g['cases'])
assert any(v[5]>0 for c in g['cases'] for v in c['vertices'])
assert (root/'src/data/thermometer24.json.gz').read_bytes()==(base/'geometry.json.gz').read_bytes()
print(json.dumps(dict(temperature_queries=192,queue_entries=sum(len(q['queue']) for c in r['cases'] for q in c['queries']),altitude_queries=277,sky_queries=481,meter_ticks=5608,meter_snapshots=1184,gauge_states=84,gauge_draw_vertices=22680,placements=6,repeat_equal=bool(a.compare_other),sha256=hashes),indent=2))
