"""Pack all original pumpkin drawing states as a small UNCOMPRESSED runtime table."""
import argparse, hashlib, json, struct
from pathlib import Path
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('source',type=Path);p.add_argument('output',type=Path)
p.add_argument('--fixture',type=Path)
a=p.parse_args();raw=a.source.read_bytes();source=json.loads(raw)
assert source['format']=='DB24/2'
rows={r['value']:r for r in source['draws']}
assert len(rows)==32
geometries=[];lookup={};records=[]
for contents in (131,244):
    for data in range(8):
        value=contents|(data<<14);r=rows[value];dead=rows[value|(8<<14)]
        assert {k:v for k,v in r.items() if k!='value'}=={k:v for k,v in dead.items() if k!='value'}
        # Existing canonical data already contains the even-size variants with
        # the dead bit set. Keep those bytes and reuse them through lookup.
        if data%2==0: continue
        ids=[]
        for mode in ('ui','first','third','world','world_turned','projected'):
            assert len(r[mode])==1
            b=r[mode][0];texture=b['texture'].encode();vs=b['vertices'];indices=b['indices']
            packed=struct.pack('<H',len(texture))+texture+struct.pack('<II',len(vs),len(indices))
            packed+=b''.join(struct.pack('<5f4B',*v) for v in vs)+struct.pack('<'+'I'*len(indices),*indices)
            if packed not in lookup:lookup[packed]=len(geometries);geometries.append(packed)
            ids.append(lookup[packed])
        scalars=r['icon_view']+r['icon_offset']+[r['icon_scale'],r['first_person_scale']]+r['first_person_rotation']+r['first_person_offset']
        records.append(struct.pack('<7IB3x14f',value,*ids,r['billboard'],*scalars))
blob=b'DB24\x02\0\0\0'+struct.pack('<II',len(geometries),len(records))+b''.join(geometries+records)
a.output.parent.mkdir(parents=True,exist_ok=True);a.output.write_bytes(blob)
if a.fixture:
    values=[131,131|(1<<14),131|(7<<14),244]
    fixture=dict(format=source['format'],draws=[rows[v] for v in values],
        full_source_sha256=hashlib.sha256(raw).hexdigest(),
        scope='Direct original DrawBlock checkpoints for mature, absent-catalog intermediate and seedling states. All six original drawing contexts; expected data not produced by Rust.')
    a.fixture.parent.mkdir(parents=True,exist_ok=True)
    a.fixture.write_text(json.dumps(fixture,separators=(',',':'))+'\n',encoding='utf8')
print(json.dumps(dict(models=len(records),geometries=len(geometries),bytes=len(blob),
    source_sha256=hashlib.sha256(raw).hexdigest(),runtime_sha256=hashlib.sha256(blob).hexdigest())))
