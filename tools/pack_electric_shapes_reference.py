"""Original mounted meshes/boxes; wire display uses two thin strips per face."""
import argparse,gzip,hashlib,json
from pathlib import Path
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--reference',type=Path,required=True);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
raw=a.reference.read_bytes();r=json.loads(raw);assert r['format']=='ELECTRIC-SHAPES24/1'
# Same face convention as the terrain renderer.
cube=[[(0,0,1),(1,0,1),(1,1,1),(0,1,1)],[(1,0,1),(1,0,0),(1,1,0),(1,1,1)],[(1,0,0),(0,0,0),(0,1,0),(1,1,0)],[(0,0,0),(0,0,1),(0,1,1),(0,1,0)],[(0,1,1),(1,1,1),(1,1,0),(0,1,0)],[(0,0,0),(1,0,0),(1,0,1),(0,0,1)]]
blocks=[]
for b in r['blocks']:
    variants=[]
    for v in b['variants']:
        vertices=list(v['vertices']);indices=list(v['indices'])
        if b['id']==133:
            for box in v['boxes']:
                if box[3:]==box[:3]:continue
                ext=[box[i+3]-box[i] for i in range(3)];axis=min(range(3),key=ext.__getitem__);plane=[i for i in range(3) if i!=axis]
                for narrow in plane:
                    lo=box[:3].copy();hi=box[3:].copy();mid=(lo[narrow]+hi[narrow])/2;lo[narrow]=mid-.03125;hi[narrow]=mid+.03125
                    for face,points in enumerate(cube):
                        start=len(vertices)
                        for i,point in enumerate(points):
                            pos=[lo[j]+point[j]*(hi[j]-lo[j]) for j in range(3)]
                            uv=[(233%16+(i in [1,2]))/16,(233//16+(i in [0,1]))/16]
                            vertices.append(pos+uv+[face])
                        indices.extend(start+i for i in [0,1,2,0,2,3])
        variants.append(dict(boxes=v['boxes'],vertices=vertices,painted_uv=[v[3:5] for v in vertices],indices=indices,transparent_faces=[True]*6))
    blocks.append(dict(id=b['id'],kind='electric',full_block=0,full_paintable=False,variants=variants))
out=dict(blocks=blocks,fence_support_ids=r['fence_support_ids'])
packed=json.dumps(out,separators=(',',':')).encode();compressed=gzip.compress(packed,mtime=0)
a.output.parent.mkdir(parents=True,exist_ok=True);a.output.write_bytes(compressed)
manifest=dict(format='ELECTRIC-SHAPES-DATA24/1',source_sha256=hashlib.sha256(raw).hexdigest(),packed_sha256=hashlib.sha256(packed).hexdigest(),gzip_sha256=hashlib.sha256(compressed).hexdigest(),blocks=len(blocks),variants=sum(len(b['variants']) for b in blocks),source_meshes_for=[138,139,141,142],wire_display_adapted=True,wire_collision_boxes_original=True)
a.output.with_suffix('.manifest.json').write_text(json.dumps(manifest,indent=2)+'\n',encoding='utf8');print(json.dumps(manifest))
