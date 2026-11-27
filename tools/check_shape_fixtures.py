"""Validate and optionally pack the original slab/stair shapes and movement traces."""
import argparse
import gzip
import hashlib
import json
import math
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PIN = '74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'

def check(directory):
    raw = (directory / 'shapes.json').read_bytes()
    shapes = json.loads(raw)
    assert shapes['format'] == 'S24/1' and shapes['assembly_sha256'] == PIN
    assert len(shapes['blocks']) == 18
    variants = 0
    for block in shapes['blocks']:
        assert len(block['variants']) == (2 if block['kind'] == 'slab' else 24)
        for i, variant in enumerate(block['variants']):
            assert variant['data'] == i
            assert len(variant['vertices']) == len(variant['painted_uv'])
            assert len(variant['indices']) % 3 == 0
            assert all(0 <= n < len(variant['vertices']) for n in variant['indices'])
            assert all(math.isfinite(n) for v in variant['vertices'] for n in v)
            assert all(0 <= v[5] < 6 for v in variant['vertices'])
            for box in variant['boxes']:
                assert all(0 <= box[a] < box[a+3] <= 1 for a in range(3))
            variants += 1
    for name, digest in shapes['model_sha256'].items():
        path = ROOT / 'assets/imported/Models' / (name + '.bin')
        if path.exists():
            assert hashlib.sha256(path.read_bytes()).hexdigest() == digest
    manifest = json.loads((directory / 'manifest.json').read_text(encoding='utf-8-sig'))
    assert hashlib.sha256(raw).hexdigest() == manifest['shapes_sha256']
    trace = (directory / 'reference.json').read_bytes()
    assert hashlib.sha256(trace).hexdigest() == manifest['sha256']
    ref = json.loads(trace)
    assert ref['assemblies']['Survivalcraft.exe'] == PIN
    assert len(ref['cases']) == manifest['cases'] == 27
    assert sum(len(c['frames']) for c in ref['cases']) == manifest['frames'] == 3180
    print(f'Validated {variants} variants / 18 block types and 27 movement cases / 3180 frames.')
    return raw, trace

if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--pack', action='store_true')
    p.add_argument('--compare-other', type=Path)
    args = p.parse_args()
    raw, trace = check(ROOT / 'tests/fixtures/shapes24')
    if args.compare_other:
        assert (raw, trace) == check(args.compare_other)
        print('Repeated original exports are byte-identical.')
    data = json.loads(raw)
    interactions = dict(placements=data.pop('placements'), blocks=[])
    for block in data['blocks']:
        rays = dict(id=block['id'], variants=[])
        for v in block['variants']:
            rays['variants'].append(dict(data=v['data'], rays=v.pop('rays')))
        interactions['blocks'].append(rays)
    def encode(value):
        return gzip.compress(json.dumps(value,separators=(',',':')).encode('utf-8'),mtime=0)
    packed = encode(data)
    path = ROOT / 'src/data/block-shapes24.json.gz'
    interaction_path = ROOT / 'tests/fixtures/shapes24/interactions.json.gz'
    if args.pack:
        path.write_bytes(packed)
        interaction_path.write_bytes(encode(interactions))
    assert json.loads(gzip.decompress(path.read_bytes())) == data
    assert json.loads(gzip.decompress(interaction_path.read_bytes())) == interactions
    print('Embedded shape table matches original export: ' + hashlib.sha256(raw).hexdigest())
