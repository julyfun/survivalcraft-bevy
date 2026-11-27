"""Validate original pickable trajectories, RNG, provenance and repeated exports."""
import argparse
import hashlib
import json
import math
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PIN = '74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
RAW = '684c451a51342a302ff3d3f899ebbf2816f4f3def375f29192db6c76c97da12f'


def check(path):
    raw = (path/'reference.json').read_bytes()
    r = json.loads(raw)
    m = json.loads((path/'manifest.json').read_bytes())
    assert r['format'] == m['format'] == 'P24/1' and r['version'] == '2.4.40.8'
    assert hashlib.sha256(raw).hexdigest() == m['sha256'] == RAW
    assert r['assemblies'] == m['assemblies'] and r['assemblies']['Survivalcraft.exe'] == PIN
    for name, digest in r['assemblies'].items():
        source = ROOT/('target/reference-runtime' if name.endswith(('.dll', '.exe')) else 'assets/imported')/name
        assert hashlib.sha256(source.read_bytes()).hexdigest() == digest
    assert len(r['cases']) == m['cases'] == 47
    assert sum(len(c['frames']) for c in r['cases']) == m['frames'] == 3739
    assert len(r['metadata']) == 1024 and [p['id'] for p in r['metadata']] == list(range(1024))
    assert len(r['random_samples']) == 160
    assert all(math.isfinite(v) for s in r['random_samples'] for v in s['velocity'])
    for c in r['cases']:
        assert len(c['frames']) == c['ticks']
        for i, f in enumerate(c['frames'], 1):
            assert f['tick'] == i and f['time'] > c['start_time']
            assert all(math.isfinite(v) for v in f['item']['position']+f['item']['velocity'])
            assert len(f['inventories']) == len(c['players'])
            assert all(len(inv['slots']) == 26 for inv in f['inventories'])
        assert set(c['saved_fields'] or []).issubset({'Value', 'Count', 'Position', 'Velocity', 'CreationTime', 'StuckMatrix'})
    properties = json.loads((ROOT/'src/data/pickable-properties24.json').read_bytes())
    assert properties['items'] == r['metadata'] and properties['assemblies'] == r['assemblies']
    print(f'Validated P24/1: 47 cases / 3739 frames / 160 RNG samples / {RAW}.')
    return raw


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--compare-other', type=Path)
    args = p.parse_args()
    raw = check(ROOT/'tests/fixtures/pickables24')
    if args.compare_other:
        assert raw == check(args.compare_other)
        print('Repeated original exports are byte-identical.')
