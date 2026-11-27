"""Compare packed runtime geometry with independently retained original DrawBlock captures."""
import argparse
import gzip
import hashlib
import json
import struct
from pathlib import Path

p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--compare-other',type=Path)
args=p.parse_args()
root=Path(__file__).resolve().parents[1]
directory=root/'tests/fixtures/draw24'
manifest=json.loads((directory/'manifest.json').read_bytes())
initialization=(directory/'initialization.json').read_bytes()
assert hashlib.sha256(initialization).hexdigest()==manifest['initialization_sha256']
assert json.loads(initialization)==dict(initialized=258,failed=[])
original=gzip.decompress((directory/'reference.json.gz').read_bytes())
compressed=(root/'src/data/draw-models24.bin.gz').read_bytes()
packed=gzip.decompress(compressed)
assert hashlib.sha256(original).hexdigest()==manifest['reference_sha256']
assert hashlib.sha256(packed).hexdigest()==manifest['packed_sha256']
assert hashlib.sha256(compressed).hexdigest()==manifest['gzip_sha256']
data=json.loads(original)
assert data['assemblies']==manifest['assemblies'] and len(data['draws'])==1596
assert packed[:8]==b'DB24\x02\0\0\0'
ng,nm=struct.unpack_from('<II',packed,8)
pos=16
geometries=[]
for _ in range(ng):
    begin=pos
    n=struct.unpack_from('<H',packed,pos)[0];pos+=2+n
    nv,ni=struct.unpack_from('<II',packed,pos);pos+=8+nv*24+ni*4
    geometries.append(packed[begin:pos])
for d in data['draws']:
    record=struct.unpack_from('<7IB3x14f',packed,pos);pos+=88
    assert d['value']==record[0] and bool(record[7])==d['billboard']
    for mode,geometry in zip(['ui','first','third','world','world_turned','projected'],record[1:7]):
        assert len(d[mode])==1
        b=d[mode][0];texture=b['texture'].encode();vertices=b['vertices'];indices=b['indices']
        expected=(struct.pack('<H',len(texture))+texture+struct.pack('<II',len(vertices),len(indices))
                  +b''.join(struct.pack('<5f4B',*v) for v in vertices)
                  +struct.pack('<'+'I'*len(indices),*indices))
        assert geometries[geometry]==expected,(d['value'],mode)
    scalars=(d['icon_view']+d['icon_offset']+[d['icon_scale'],d['first_person_scale']]
             +d['first_person_rotation']+d['first_person_offset'])
    assert struct.pack('<14f',*record[8:])==struct.pack('<14f',*scalars)
assert pos==len(packed)
if args.compare_other:
    assert original==(args.compare_other/'draws.json').read_bytes(),'Original repeat changed'
    assert initialization==(args.compare_other/'initialization.json').read_bytes()
print(json.dumps(dict(values=nm,captures=nm*6,unique_geometries=ng,packed_fields_equal_original=True,repeat_equal=bool(args.compare_other))))
