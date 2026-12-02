"""Keep only directly consumed CI samples; full original exports stay in target."""
import argparse,itertools,json
from pathlib import Path
def core_hashes(d):
    d['assemblies']={k:v for k,v in d['assemblies'].items() if k in ['Engine.dll','EntitySystem.dll','Survivalcraft.exe','BlocksData.txt']}
    return d
def drop(source,destination):
    d=core_hashes(json.loads(source.read_bytes()))
    for c in d['cases']:
        c['colors_rle']=[[len(list(group)),key] for key,group in itertools.groupby(c.pop('colors'))]
    destination.write_text(json.dumps(d,separators=(',',':')),encoding='utf8')
def collapse(source,destination):
    d=core_hashes(json.loads(source.read_bytes()));pages={}
    for value,support,destructible in d.pop('rules'):
        page=pages.setdefault((value&0xffffffff)>>14,[0]*1024)
        page[value&1023]=1+2*support+4*destructible
    d['rule_pages']=[[data,[[len(list(g)),k] for k,g in itertools.groupby(page)]] for data,page in pages.items()]
    for m in d['meshes']:
        points=m.pop('points');colors=m.pop('colors');indices=m.pop('indices');samples={}
        for tri in [indices[i:i+3] for i in range(0,len(indices),3)]:
            a,b,c=[points[i] for i in tri]
            v=[b[i]-a[i] for i in range(3)];w=[c[i]-a[i] for i in range(3)]
            normal=[-(v[1]*w[2]-v[2]*w[1]),-(v[2]*w[0]-v[0]*w[2]),-(v[0]*w[1]-v[1]*w[0])]
            axis=max(range(3),key=lambda i:abs(normal[i]));face={(2,1):0,(0,1):1,(2,-1):2,(0,-1):3,(1,1):4,(1,-1):5}[(axis,1 if normal[axis]>0 else -1)]
            for i in tri:
                key=(*map(round,points[i]),face);r,g,b=colors[i];color=(r<<16)|(g<<8)|b
                assert key not in samples or samples[key]==color
                samples[key]=color
        m['samples']=[[*key,color] for key,color in sorted(samples.items())]
    destination.write_text(json.dumps(d,separators=(',',':')),encoding='utf8')
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('kind',choices=['drop','collapse']);p.add_argument('source',type=Path);p.add_argument('destination',type=Path);a=p.parse_args()
    (drop if a.kind=='drop' else collapse)(a.source,a.destination)
    print(a.destination,a.destination.stat().st_size,'bytes')
