"""Check actual original body-fire, match and particle evidence and independent repeat."""
import argparse,gzip,hashlib,json
from pathlib import Path
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--compare-other',type=Path);a=p.parse_args()
root=Path(__file__).resolve().parents[1];base=root/'tests/fixtures/onfire24';meta=json.loads((root/'src/data/explosion-properties24.json').read_bytes());hashes=[]
for file,manifest in [('reference.json','manifest.json'),('particles.json','particles-manifest.json'),('matches.json','matches-manifest.json')]:
    raw=(base/file).read_bytes();data=json.loads(raw);m=json.loads((base/manifest).read_bytes());assert hashlib.sha256(raw).hexdigest()==m['sha256'];hashes.append(m['sha256'])
    assert data['assemblies']==m['assemblies']
    assert all(meta['assemblies'][k]==v for k,v in m['assemblies'].items())
    if file!='particles.json':assert m['assemblies']==meta['assemblies']
    if (base/(file+'.gz')).exists():assert gzip.decompress((base/(file+'.gz')).read_bytes())==raw
    if a.compare_other:
        for name in [file,manifest]+([file+'.gz'] if (base/(file+'.gz')).exists() else []):assert (base/name).read_bytes()==(a.compare_other/name).read_bytes(),name
r=json.loads((base/'reference.json').read_bytes());c={c['name']:c for c in r['cases']}
assert len(r['contacts'])==5320 and len(r['cases'])==15
assert {v['value']&1023 for v in r['contacts']}=={104,209}
touch=c['touch_five_and_leave']['frames'];assert any(f['touches'] and f['duration']==0 and f['health']<1 for f in touch)
assert next(f for f in touch if f['duration']>0)['count']==5
assert c['water_equal_half']['frames'][-1]['duration']>0 and c['water_over_half']['frames'][0]['duration']==0
assert c['water_over_half']['frames'][0]['particles'] and not c['water_over_half']['frames'][1]['particles']
assert c['magma_equal_fifth']['frames'][-1]['duration']==0 and c['magma_over_fifth']['frames'][0]['duration']>=12
assert c['magma_contact_damage']['frames'][-1]['health']<1
assert all(f['next']==0 and not f['touches'] for f in c['not_added']['frames'])
strict=c['strict_next_check']['frames'];assert strict[1]['time']==strict[0]['next'] and strict[1]['random']==strict[0]['random']
assert c['invulnerable_still_burns']['frames'][-1]['health']==1 and c['invulnerable_still_burns']['frames'][-1]['duration']>0
reload=c['save_reload_duration_only']['frames'][59];assert reload['saved_duration']>0 and reload['attacker']==0
parts=json.loads((base/'particles.json').read_bytes());assert len(parts['frames'])==240 and all(len(f['particles'])==25 for f in parts['frames'])
assert parts['frames'][0]['random']==parts['frames'][9]['random']
assert any(f['stopped'] and not f['finished'] for f in parts['frames']) and parts['frames'][-1]['finished']
matches=json.loads((base/'matches.json').read_bytes());assert len(matches['cases'])==7 and sum(len(c['frames']) for c in matches['cases'])==140
assert all(f['accepted'] for c in matches['cases'] if c['has_component'] for f in c['frames'])
print(json.dumps(dict(cases=len(c),frames=sum(len(c['frames']) for c in r['cases']),contact_queries=len(r['contacts']),match_calls=140,particle_states=6000,repeat_equal=bool(a.compare_other),sha256=hashes),indent=2))
