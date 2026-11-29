"""Pack original two stateful electric world geometry; never include expected simulation traces."""
import argparse,gzip,hashlib,json
from pathlib import Path
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--reference',type=Path,required=True)
p.add_argument('--output',type=Path,required=True)
a=p.parse_args();raw=a.reference.read_bytes();r=json.loads(raw)
assert r['format']=='STATEFUL-ELECTRIC24/1'
blocks=[]
for b in r['shapes']:
    assert len(b['variants'])==24
    variants=[dict(boxes=v['boxes'],vertices=v['vertices'],indices=v['indices'],painted_uv=[p[3:5] for p in v['vertices']],transparent_faces=v['transparent_faces']) for v in b['variants']]
    blocks.append(dict(id=b['id'],kind='logic',full_block=0,full_paintable=False,variants=variants))
assert len(blocks)==2
packed=json.dumps(blocks,separators=(',',':')).encode();compressed=gzip.compress(packed,mtime=0)
a.output.parent.mkdir(parents=True,exist_ok=True);a.output.write_bytes(compressed)
manifest=dict(format='STATEFUL-ELECTRIC-SHAPES24/1',source_sha256=hashlib.sha256(raw).hexdigest(),packed_sha256=hashlib.sha256(packed).hexdigest(),gzip_sha256=hashlib.sha256(compressed).hexdigest(),blocks=2,variants=48,source_world_vertices=sum(len(v['vertices']) for b in blocks for v in b['variants']),simulation_traces_embedded=False)
a.output.with_suffix('.manifest.json').write_text(json.dumps(manifest,indent=2)+'\n',encoding='utf8')
print(json.dumps(manifest))
