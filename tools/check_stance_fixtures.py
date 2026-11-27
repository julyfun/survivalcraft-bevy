"""Validate original crouch/recovery provenance; pack the immutable offset ordering."""
import argparse, hashlib, json, math
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
PIN='74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
def check(directory):
    manifest=json.loads((directory/'manifest.json').read_text(encoding='utf-8-sig'))
    assert manifest['format']=='ST24/1' and manifest['assemblies']['Survivalcraft.exe']==PIN
    raw={name:(directory/name).read_bytes() for name in manifest['files']}
    for name,digest in manifest['files'].items():assert hashlib.sha256(raw[name]).hexdigest()==digest
    ref=json.loads(raw['reference.json']);assert ref['format']=='ST24/1' and ref['assemblies']==manifest['assemblies']
    assert len(ref['cases'])==manifest['cases']==30
    count=0
    for c in ref['cases']:
        assert len(c['frames'])==c['ticks']
        for i,f in enumerate(c['frames'],1):
            assert i==f['tick']
            assert all(math.isfinite(v) for v in f['position']+f['velocity']+f['eye']+[f['crouch'],f['target'],f['crushed']])
            count+=1
    assert count==manifest['frames']==3390
    offsets=json.loads(raw['free-space-offsets.json'])
    assert len(offsets)==125 and len({tuple(v) for v in offsets})==125
    assert offsets[0]==[0,0,0]
    for name,digest in manifest['assemblies'].items():
        path=ROOT/'assets/imported'/name
        if path.exists():assert hashlib.sha256(path.read_bytes()).hexdigest()==digest
    print(f'Validated original stance: 30 cases / {count} frames / 125 ordered recovery offsets.')
    return raw
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--pack',action='store_true');p.add_argument('--compare-other',type=Path);args=p.parse_args()
    raw=check(ROOT/'tests/fixtures/stance24')
    if args.compare_other:assert raw==check(args.compare_other);print('Repeated original exports are byte-identical.')
    path=ROOT/'src/data/free-space-offsets24.json'
    if args.pack:path.write_bytes(raw['free-space-offsets.json'])
    assert path.read_bytes()==raw['free-space-offsets.json']
