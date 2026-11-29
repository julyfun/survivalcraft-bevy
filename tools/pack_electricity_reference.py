"""Pack original immutable connector/orientation tables, not simulation traces."""
import argparse
import gzip
import hashlib
import json
from pathlib import Path
import struct

p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--reference',type=Path,required=True)
p.add_argument('--output',type=Path,required=True)
a=p.parse_args()
raw=a.reference.read_bytes()
r=json.loads(raw)
assert r['format']=='ELECTRICITY24/1'
ids=list(r['ids'].values())
assert len(ids)==12 and len(set(ids))==12
rows={(row['id'],row['data']):row for row in r['connectors']}
assert len(rows)==12*256
data=bytearray(b'ECT24\0')+struct.pack('<12H',*ids)
assert len(r['paths'])==120
for path in r['paths']:
    data+=struct.pack('<6b',*([-128]*6 if path is None else path))
assert len(r['directions'])==36 and len(r['faces'])==30
data+=bytes(255 if d is None else d for d in r['directions'])
data+=bytes(r['faces'])
for mask in range(64):
    connected=rows[(133,mask)]['connected']
    assert len(connected)==6
    data+=bytes(connected)
for packed in range(256):
    assert rows[(133,packed)]['connected']==rows[(133,packed&63)]['connected']
for block in ids:
    for packed in range(256):
        ports=rows[(block,packed)]['ports']
        assert len(ports)==36 and all(t in [None,0,1,2] for t in ports)
        data+=bytes(255 if t is None else t for t in ports)
compressed=gzip.compress(data,mtime=0)
a.output.parent.mkdir(parents=True,exist_ok=True)
a.output.write_bytes(compressed)
manifest=dict(format='ELECTRICITY-DATA24/1',source_sha256=hashlib.sha256(raw).hexdigest(),
              packed_sha256=hashlib.sha256(data).hexdigest(),gzip_sha256=hashlib.sha256(compressed).hexdigest(),
              ids=ids,paths=120,directions=36,faces=30,wire_masks=384,port_queries=110592,
              simulation_traces_embedded=False)
a.output.with_suffix('.manifest.json').write_text(json.dumps(manifest,indent=2)+'\n',encoding='utf8')
print(json.dumps(manifest))
