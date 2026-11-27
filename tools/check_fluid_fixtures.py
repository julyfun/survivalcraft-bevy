"""Check F24/1 provenance, trace coverage, geometry samples and repeat export."""
import argparse
import hashlib
import json
import math
from pathlib import Path
ROOT = Path(__file__).resolve().parents[1]
PIN = '74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'

def check(directory):
    manifest = json.loads((directory / 'manifest.json').read_text(encoding='utf-8-sig'))
    raw = (directory / 'reference.json').read_bytes()
    assert hashlib.sha256(raw).hexdigest() == manifest['sha256']
    r = json.loads(raw)
    assert r['format'] == manifest['format'] == 'F24/1' and r['version'] == '2.4.40.8'
    assert r['assemblies'] == manifest['assemblies'] and r['assemblies']['Survivalcraft.exe'] == PIN
    assert len(r['cases']) == manifest['cases'] == 22
    frames = 0
    for c in r['cases']:
        assert len(c['frames']) == c['ticks']
        for tick, f in enumerate(c['frames'], 1):
            assert f['tick'] == tick
            assert all(math.isfinite(v) for v in f['position'] + f['velocity'] + [f['depth'], f['factor'], f['time']])
            assert 0 <= f['factor'] <= 1 and f['depth'] >= 0
            assert f['fluid'] in (None, 18, 92, 232, 233)
            frames += 1
    assert frames == manifest['frames'] == 3930
    assert len(r['queries']) == manifest['queries'] == 1013
    assert len(r['vertices']) == manifest['vertices'] == 512
    assert len(r['levels']) == 96
    assert r['queries'][-1]['cell'] == r['queries'][-2]['cell'] == [-32, 65, -32]
    assert r['queries'][-1]['flow'] == r['queries'][-2]['flow']
    assert r['queries'][9]['flow'] != r['queries'][-2]['flow']  # eviction changes time of first sampling
    for v in r['vertices']:
        assert len(v['values']) == 9 and len(v['corners']) == 4
        assert len(v['top_uv']) == len(v['top_y']) == 4
        assert v['top_indices'] == [0, 1, 2, 2, 3, 0]
        assert all(0 <= h <= 1 for h in v['corners'])
    for name, digest in manifest['assemblies'].items():
        p = ROOT / 'assets/imported' / name
        if p.exists():
            assert hashlib.sha256(p.read_bytes()).hexdigest() == digest
    print(f'Validated F24/1: 22 cases / {frames} frames / 1013 queries / 512 corner grids / {manifest["sha256"]}.')
    return raw

if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--compare-other', type=Path)
    args = p.parse_args()
    raw = check(ROOT / 'tests/fixtures/fluids24')
    if args.compare_other:
        assert raw == check(args.compare_other)
        print('Repeated original exports are byte-identical.')
