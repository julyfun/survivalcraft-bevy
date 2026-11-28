"""Replay body-panel feeding in private hidden native windows without OS input."""
import argparse,hashlib,json,os,shutil,subprocess,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,required=True);p.add_argument('--save-dir',type=Path,required=True);p.add_argument('--kinds',nargs='+',default=['cooked','milk','soup','full','creative','sick','rejection']);p.add_argument('--dpi',type=int,default=1);p.add_argument('--locale',default='en-US');a=p.parse_args()
binary=a.binary.resolve();directory=a.save_dir.resolve();directory.mkdir(parents=True,exist_ok=True);env=os.environ.copy();rustc=subprocess.check_output(['rustup','which','rustc'],text=True).strip();env['PATH']=str(binary.parent/'deps')+os.pathsep+str(Path(rustc).parent)+os.pathsep+env.get('PATH','')
if os.name=='nt':env.setdefault('WGPU_BACKEND','dx12')
sha=hashlib.sha256(binary.read_bytes()).hexdigest();output=ROOT/'validation'/f'feeding-native-{a.locale}-dpi{a.dpi}-report.json';previous=json.loads(output.read_bytes()) if output.exists() else {};combined={x['kind']:x for x in previous.get('cases',[])} if previous.get('binary_sha256')==sha else {}
for kind in a.kinds:
 private=directory/kind;assert not private.exists(),'Native feeding replay needs fresh private directories';private.mkdir();name=f'feeding-ui-{kind}-{a.locale}-dpi{a.dpi}';report=ROOT/'validation'/f'{name}.json';old=json.loads(report.read_bytes()).get('images') if report.exists() else None;log=private/'native.log'
 with log.open('w',encoding='utf8') as stream:
  subprocess.run([str(binary),'--capture-feeding-ui',kind,'--capture-feeding-dpi',str(a.dpi),'--locale',a.locale,'--save-dir',str(private)],cwd=ROOT,env=env,stdout=stream,stderr=subprocess.STDOUT,timeout=62,check=True,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
 assert json.loads(report.read_bytes())['images']!=old,'Stale native feeding report'
 shutil.copyfile(ROOT/'target'/f'feeding-portrait-{kind}.png',ROOT/'validation'/f'feeding-portrait-{kind}-{a.locale}-dpi{a.dpi}.png')
 mode='creative' if kind=='creative' else 'survival';save=private/f'{mode}-feeding-{kind}-42.server.json'
 subprocess.run([sys.executable,str(ROOT/'tools/check_feeding_native.py'),'--report',str(report),'--save',str(save),'--log',str(log)],cwd=ROOT,check=True)
 check=ROOT/'validation'/f'{name}-check.json';entry=json.loads(check.read_bytes());entry['binary_sha256']=sha;check.write_text(json.dumps(entry,indent=2)+'\n',encoding='utf8');combined[kind]=entry
 output.write_text(json.dumps(dict(binary_sha256=sha,cases=list(combined.values()),physical_input_claimed=False),indent=2)+'\n',encoding='utf8')
assert hashlib.sha256(binary.read_bytes()).hexdigest()==sha,'Executable changed during capture'
print(output.read_text(encoding='utf8'))
