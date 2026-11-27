"""Validate the original dynamic-body oracle and optional repeat export."""
import argparse,hashlib,json,math
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
PIN='74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
def check(directory):
    manifest=json.loads((directory/'manifest.json').read_text(encoding='utf-8-sig'))
    raw=(directory/'reference.json').read_bytes();assert hashlib.sha256(raw).hexdigest()==manifest['sha256']
    r=json.loads(raw);assert r['format']==manifest['format']=='B24/1' and r['version']=='2.4.40.8'
    assert r['assemblies']==manifest['assemblies'] and r['assemblies']['Survivalcraft.exe']==PIN
    assert len(r['cases'])==manifest['cases']==21
    frames=states=0
    for c in r['cases']:
        assert len(c['frames'])==c['ticks'];assert sorted(c['order'])==list(range(len(c['actors'])))
        for tick,f in enumerate(c['frames'],1):
            assert f['tick']==tick and len(f['bodies'])==len(c['actors']);frames+=1
            for s in f['bodies']:
                assert all(math.isfinite(v) for v in s['position']+s['velocity']+s['standing_velocity']+[s['crouch'],s['target'],s['crushed']]);states+=1
        assert sum(s['contacts'] for s in c['frames'][-1]['bodies'])>0
    assert frames==manifest['frames']==2400 and states==manifest['states']==5100
    for name,digest in manifest['assemblies'].items():
        p=ROOT/'assets/imported'/name
        if p.exists():assert hashlib.sha256(p.read_bytes()).hexdigest()==digest
    print(f'Validated original body oracle: 21 cases / {frames} simulation frames / {states} body states / {manifest["sha256"]}.')
    return raw
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--compare-other',type=Path);args=p.parse_args()
    raw=check(ROOT/'tests/fixtures/bodies24')
    if args.compare_other:assert raw==check(args.compare_other);print('Repeated original exports are byte-identical.')
