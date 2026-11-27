"""Validate provenance/shape of the original movement traces and optional repeated export."""
import argparse,hashlib,json,math
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
PIN='74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
def check(directory):
    manifest=json.loads((directory/'manifest.json').read_text(encoding='utf-8-sig'))
    raw=(directory/manifest['file']).read_bytes();digest=hashlib.sha256(raw).hexdigest()
    assert digest==manifest['sha256']
    reference=json.loads(raw)
    assert reference['format']==manifest['format']=='M24/1'
    assert reference['version']==manifest['version']=='2.4.40.8'
    assert reference['assemblies']==manifest['assemblies']
    assert reference['assemblies']['Survivalcraft.exe']==PIN
    cases=reference['cases'];assert len(cases)==manifest['cases']==17
    assert len({c['name'] for c in cases})==len(cases)
    count=0
    for case in cases:
        assert len(case['frames'])==case['ticks']
        for i,frame in enumerate(case['frames'],1):
            assert frame['tick']==i
            assert len(frame['position'])==len(frame['velocity'])==3
            assert all(math.isfinite(v) for v in frame['position']+frame['velocity'])
            count+=1
    assert count==manifest['frames']==1410
    for name in ['BlocksData.txt','Database.xml']:
        path=ROOT/'assets/imported'/name
        if path.exists():assert hashlib.sha256(path.read_bytes()).hexdigest()==manifest['assemblies'][name]
    print(f'Verified {len(cases)} original movement cases / {count} frames / SHA256 {digest}.')
    return digest
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--compare-other',type=Path)
    args=p.parse_args();digest=check(ROOT/'tests/fixtures/movement24')
    if args.compare_other:
        assert digest==check(args.compare_other)
        print('Independent original exports are byte-identical.')
