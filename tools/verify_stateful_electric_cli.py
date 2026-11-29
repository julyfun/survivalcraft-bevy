"""Reject unsafe course combinations before creating or changing save directories."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary',type=Path,required=True)
a=p.parse_args()
binary=a.binary.resolve()
env=os.environ.copy()
rustc=Path(subprocess.check_output(['rustup','which','rustc'],text=True).strip())
env['PATH']=os.pathsep.join([str(binary.parent/'deps'),str(rustc.parent),env.get('PATH','')])
rows=[]
with tempfile.TemporaryDirectory(prefix='stateful-electric-cli-',dir=ROOT/'target') as temporary:
    root=Path(temporary)
    sentinel=root/'keep.txt';sentinel.write_bytes(b'private existing directory')
    cases=[(['--stateful-electric-course'],None),
        (['--stateful-electric-course','--save-dir',str(root)],None),
        (['--stateful-electric-course','--ranged-course','--save-dir',str(root/'mixed')],root/'mixed'),
        (['--capture-stateful-electric','--connect','127.0.0.1:1','--save-dir',str(root/'remote')],root/'remote'),
        (['--stateful-electric-course','--vital-stats-course','--save-dir',str(root/'stats')],root/'stats'),
        (['--stateful-electric-course','--delay-gates-course','--save-dir',str(root/'two-electric')],root/'two-electric'),
        (['--stateful-electric-course','--load-save',str(root/'absent.server.json'),'--save-dir',str(root/'load')],root/'load')]
    for args,path in cases:
        result=subprocess.run([str(binary),*args],cwd=ROOT,env=env,capture_output=True,text=True,timeout=20,
            creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
        assert result.returncode!=0,(args,result.stdout,result.stderr)
        assert any(s in result.stdout+result.stderr for s in ['Acceptance course requires','Choose one test course','Ranged course requires','--load-save cannot be combined']),result.stderr
        assert path is None or not path.exists(),args
        assert sentinel.read_bytes()==b'private existing directory'
        rows.append(dict(arguments=[s.replace(str(root),'<private>') for s in args],rejected=True,no_private_directory_created=True))
report=dict(binary_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),cases=rows)
(ROOT/'validation/stateful-electric-cli-rejections.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8')
print(json.dumps(report))
