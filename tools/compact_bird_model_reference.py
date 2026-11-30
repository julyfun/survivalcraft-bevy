"""Keep direct original two-frame windows for CI; full executions stay local."""
import argparse, copy, hashlib, json
from pathlib import Path
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('source',type=Path);p.add_argument('destination',type=Path);a=p.parse_args()
raw=a.source.read_bytes();source=json.loads(raw)
checkpoints={'walk-stop-reverse':[101,151],'fly-fold':[31,110],'dive-glide':[61,132],
 'air-water':[59,121],'feed-release':[70,101],'rotation-look':[89,140],
 'injury-death':[89,100],'clock-variable':[5,50]}
traces=[]
for row in source['traces']:
 scenario=row['name'].removeprefix(row['template']+'-')
 for start in checkpoints[scenario]:
  index=start-1
  initial=row['initial'] if index==0 else row['frames'][index-1]['state']
  initial={k:initial[k] for k in ['phase','fly','peck','bob','death','injury']}
  traces.append(dict(name=row['name']+'@'+str(start),template=row['template'],initial=initial,
                     frames=copy.deepcopy(row['frames'][index:index+2])))
source.update(traces=traces,full_source_sha256=hashlib.sha256(raw).hexdigest(),
 scope='Direct original two-frame checkpoints; expected bones and state are not derived from Rust.')
a.destination.parent.mkdir(parents=True,exist_ok=True)
a.destination.write_text(json.dumps(source,separators=(',',':'))+'\n',encoding='utf8')
print(len(traces),'windows',sum(len(t['frames']) for t in traces),'frames',a.destination.stat().st_size,'bytes')
