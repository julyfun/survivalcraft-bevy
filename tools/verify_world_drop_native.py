"""Seven logical inventory contexts and a second DPI through private native UI, normal events and authority."""
import argparse,hashlib,json,os,subprocess,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,required=True);p.add_argument('--save-dir',type=Path,required=True);p.add_argument('--kinds',nargs='+',default=['bag','creative','personal','clothing','table','furnace','chest']);p.add_argument('--dpi',type=int,default=1);a=p.parse_args()
binary=a.binary.resolve();directory=a.save_dir.resolve();directory.mkdir(parents=True,exist_ok=True);env=os.environ.copy();rustc=subprocess.check_output(['rustup','which','rustc'],text=True).strip();env['PATH']=str(binary.parent/'deps')+os.pathsep+str(Path(rustc).parent)+os.pathsep+env.get('PATH','')
if os.name=='nt':env.setdefault('WGPU_BACKEND','dx12')
reports=[];sha=hashlib.sha256(binary.read_bytes()).hexdigest();output=ROOT/'validation'/f'world-drop-native-dpi{a.dpi}-report.json'
previous=json.loads(output.read_bytes()) if output.exists() else {}
combined={x['kind']:x for x in previous.get('cases',[]) } if previous.get('binary_sha256')==sha else {}
for kind in a.kinds:
 private=directory/kind;assert not private.exists(),'Fresh private directory required';name=f'world-drop-ui-{kind}-dpi{a.dpi}';report=ROOT/'validation'/f'{name}.json';previous=json.loads(report.read_bytes())['images'] if report.exists() else None;log=directory/f'{kind}.log'
 with log.open('w',encoding='utf8') as stream:
  subprocess.run([str(binary),'--capture-world-drop-ui',kind,'--capture-world-drop-dpi',str(a.dpi),'--save-dir',str(private)],cwd=ROOT,env=env,stdout=stream,stderr=subprocess.STDOUT,timeout=58,check=True,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
 assert json.loads(report.read_bytes())['images']!=previous,'Stale capture report'
 mode='creative' if kind=='creative' else 'survival';save=private/f'{mode}-world-drop-{kind}-42.server.json'
 subprocess.run([sys.executable,str(ROOT/'tools/check_world_drop_native.py'),'--report',str(report),'--save',str(save),'--log',str(log)],cwd=ROOT,check=True)
 check=ROOT/'validation'/f'{name}-check.json';entry=json.loads(check.read_bytes());entry['binary_sha256']=sha;check.write_text(json.dumps(entry,indent=2)+'\n',encoding='utf8');reports.append(entry);combined[kind]=entry
 output.write_text(json.dumps(dict(binary_sha256=sha,cases=list(combined.values()),physical_input_claimed=False,original_framebuffer_compared=False),indent=2)+'\n',encoding='utf8')
assert hashlib.sha256(binary.read_bytes()).hexdigest()==sha,'Executable changed during capture'
result=dict(binary_sha256=sha,cases=list(combined.values()),physical_input_claimed=False,original_framebuffer_compared=False)
output.write_text(json.dumps(result,indent=2)+'\n',encoding='utf8');print(json.dumps(result,indent=2))
