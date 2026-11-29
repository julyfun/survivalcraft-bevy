"""Lossless f32 packing/deduplication of actual original queued DrawBlock triangles."""
import argparse
import gzip
import hashlib
import json
import struct
from pathlib import Path

p = argparse.ArgumentParser(description=__doc__)
p.add_argument('directory', type=Path)
p.add_argument('--expected-draws', type=int, default=1596)
p.add_argument('--output', type=Path, default=Path('src/data/draw-models24.bin.gz'))
p.add_argument('--manifest', type=Path, default=Path('tests/fixtures/draw24/manifest.json'))
p.add_argument('--reference-output', type=Path, default=Path('tests/fixtures/draw24/reference.json.gz'))
args = p.parse_args()
raw = (args.directory / 'draws.json').read_bytes()
data = json.loads(raw)
initialization_raw=(args.directory/'initialization.json').read_bytes()
initialization=json.loads(initialization_raw)
assert initialization['initialized']==258 and not initialization['failed']
assert data['format'] == 'DB24/2' and len(data['draws']) == args.expected_draws
modes = ['ui', 'first', 'third', 'world', 'world_turned', 'projected']
geometries, lookup, records = [], {}, []
vertex_count = index_count = 0
for d in data['draws']:
    ids = []
    for mode in modes:
        batches = d[mode]
        assert len(batches) == 1, (d['value'], mode, len(batches))
        b = batches[0]
        texture = b['texture'].encode()
        vertices, indices = b['vertices'], b['indices']
        assert indices and len(indices) % 3 == 0 and all(0 <= i < len(vertices) for i in indices)
        packed = (struct.pack('<H', len(texture)) + texture + struct.pack('<II', len(vertices), len(indices))
                  + b''.join(struct.pack('<5f4B', *v) for v in vertices)
                  + struct.pack('<'+'I'*len(indices), *indices))
        if packed not in lookup:
            lookup[packed] = len(geometries)
            geometries.append(packed)
            vertex_count += len(vertices)
            index_count += len(indices)
        ids.append(lookup[packed])
    scalars = (d['icon_view'] + d['icon_offset'] + [d['icon_scale'], d['first_person_scale']]
               + d['first_person_rotation'] + d['first_person_offset'])
    assert len(scalars) == 14
    records.append(struct.pack('<7IB3x14f', d['value'], *ids, d['billboard'], *scalars))
blob = b'DB24\x02\0\0\0' + struct.pack('<II', len(geometries), len(records)) + b''.join(geometries+records)
args.output.parent.mkdir(parents=True, exist_ok=True)
args.output.write_bytes(gzip.compress(blob, compresslevel=9, mtime=0))
manifest = dict(format='DB24/2', draws=len(records), captures=len(records)*6,
                geometries=len(geometries), vertices=vertex_count, indices=index_count,
                initialized_classes=258, assemblies=data['assemblies'], scope=data['scope'],
                initialization_sha256=hashlib.sha256(initialization_raw).hexdigest(),
                reference_sha256=hashlib.sha256(raw).hexdigest(),
                packed_sha256=hashlib.sha256(blob).hexdigest(),
                gzip_sha256=hashlib.sha256(args.output.read_bytes()).hexdigest())
args.manifest.parent.mkdir(parents=True, exist_ok=True)
(args.manifest.parent/'initialization.json').write_bytes(initialization_raw)
args.reference_output.parent.mkdir(parents=True, exist_ok=True)
args.reference_output.write_bytes(gzip.compress(raw,compresslevel=9,mtime=0))
args.manifest.write_text(json.dumps(manifest, indent=2)+'\n', encoding='utf-8')
print(json.dumps({k: v for k, v in manifest.items() if k not in ('assemblies', 'scope')}))
