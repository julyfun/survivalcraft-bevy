"""Validate original propagation grids, queues, provenance and repeat export."""
import argparse
import base64
import gzip
import hashlib
import json
import struct
from pathlib import Path
ROOT = Path(__file__).resolve().parents[1]
PIN = '74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'

def check(path):
    raw = (path/'reference.json').read_bytes()
    m = json.loads((path/'manifest.json').read_text(encoding='utf-8-sig'))
    r = json.loads(raw)
    assert hashlib.sha256(raw).hexdigest() == m['sha256']
    assert r['format'] == m['format'] == 'FS24/1' and r['version'] == '2.4.40.8'
    assert r['assemblies'] == m['assemblies'] and r['assemblies']['Survivalcraft.exe'] == PIN
    assert len(r['fluid_blockers']) == 1024
    assert len(r['cases']) == m['cases'] == 19
    snapshots = cells = 0
    for c in r['cases']:
        previous = -1
        for f in c['frames']:
            assert previous < f['tick'] <= c['ticks']
            previous = f['tick']
            grid = gzip.decompress(base64.b64decode(f['cells_gzip'], validate=True))
            assert len(grid) == 33*25*12*4
            assert all(v & 0x3c00 == 0 for (v,) in struct.iter_unpack('<I', grid))
            for name in ['water_pending', 'magma_pending']:
                assert len(set(map(tuple, f[name]))) == len(f[name])
            snapshots += 1
            cells += len(grid)//4
    assert snapshots == m['snapshots'] == 683 and cells == 6761700
    for name, digest in r['assemblies'].items():
        asset = ROOT/'assets/imported'/name
        if asset.exists():
            assert hashlib.sha256(asset.read_bytes()).hexdigest() == digest
    print(f'Validated FS24/1: 19 cases / {snapshots} snapshots / {cells} cells / {m["sha256"]}.')
    return raw

if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--compare-other', type=Path)
    args = p.parse_args()
    raw = check(ROOT/'tests/fixtures/spread24')
    if args.compare_other:
        assert raw == check(args.compare_other)
        print('Repeated original exports are byte-identical.')
