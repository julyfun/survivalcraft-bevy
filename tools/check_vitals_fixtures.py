"""Validate original physiology captures and independent repeat exports."""
import argparse
import gzip
import hashlib
import json
from pathlib import Path

p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--compare-other',type=Path)
a=p.parse_args()
root=Path(__file__).resolve().parents[1]
base=root/'tests/fixtures/vitals24'
raw=(base/'reference.json').read_bytes()
assert gzip.decompress((base/'reference.json.gz').read_bytes())==raw
digest=hashlib.sha256(raw).hexdigest()
manifest=json.loads((base/'manifest.json').read_bytes())
assert manifest['sha256']==digest
if a.compare_other:
    assert (a.compare_other/'reference.json').read_bytes()==raw
d=json.loads(raw)
assert d['assemblies']['Survivalcraft.exe']=='74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
for name,expected in d['assemblies'].items():
    asset=root/'assets/imported'/name
    if asset.is_file(): assert hashlib.sha256(asset.read_bytes()).hexdigest()==expected,name
w,t,fractional=d['wetness'],d['temperature'],d['fractional']
assert len(fractional)==8 and sum(len(c['frames']) for c in fractional)==9600
assert all(c['dt']==0.033333335 and c['initial']['time']==0 for c in fractional)
assert len(w)==26 and sum(c['ticks'] for c in w)==94226
assert len(t)==60 and sum(len(c['frames']) for c in t)==19860
assert {c['mode'] for c in t}=={'Creative','Survival','Challenging'}
assert {c['wet'] for c in t}=={0,1}
assert all(c['dt']==1 for c in t)
assert all(c['dt']==0.033333335 for c in w)
def wet(name): return next(c for c in w if c['name']==name and c['mode']=='Survival')
assert wet('rain')['frames'][-1]['state']['wetness']>0.99
assert all(wet(n)['frames'][-1]['state']['wetness']==0 for n in ['roof_rain','snow','dry_desert','magma_ignored'])
assert all(f['state']['wetness']==0 for f in wet('threshold_immersion')['frames'] if f['tick']<300)
assert all(wet(n)['frames'][-1]['state']['wetness']==0 for n in ['dry_8','dry_above8','dry_16','dry_above16','dry_24','dry_above24'])
notices={m['text'] for c in w for f in c['frames'] for m in f['state']['messages']}
assert 'You are completely wet' in notices and 'You are no longer wet' in notices
# Original delayed "getting wet" callback normally finds Wetness == lastWetness.
assert 'You are getting wet' not in notices
causes={f['state']['cause'] for c in t for f in c['frames']}
assert {'Froze to death','Hypothermia','Overheated'}<=causes
assert any(f['state']['blackout']>0.9 for c in t for f in c['frames'])
assert {f['state']['bar'] for c in t for f in c['frames']} >= {0,1,2,3,4,5,6}
assert all(f['state']['temperature']==12 and f['state']['health']==1 for c in t if c['mode']=='Creative' for f in c['frames'])
print(json.dumps(dict(wetness_cases=26,wetness_ticks=94226,
                     wetness_snapshots=sum(len(c['frames']) for c in w),
                     temperature_cases=60,temperature_frames=19860,
                     fractional_cases=8,fractional_frames=9600,
                     terminal_injury_causes=sorted(c for c in causes if c),
                     wetness_notices=sorted(notices),
                     repeat_equal=bool(a.compare_other),sha256=digest),indent=2))
