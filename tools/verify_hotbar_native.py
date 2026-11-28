"""Run five private hidden GPU captures and independently verify layout, drops and saved data."""
import argparse,json,os,subprocess,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,required=True);p.add_argument('--save-dir',type=Path,required=True);a=p.parse_args()
binary=a.binary.resolve();directory=a.save_dir.resolve();directory.mkdir(parents=True,exist_ok=True)
env=os.environ.copy();rustc=subprocess.check_output(['rustup','which','rustc'],text=True).strip()
env['PATH']=str(binary.parent/'deps')+os.pathsep+str(Path(rustc).parent)+os.pathsep+env.get('PATH','')
if os.name=='nt':env.setdefault('WGPU_BACKEND','dx12')
reports=[]
for mode,scale,dpi in [('Survival',.7,1),('Survival',.7,2),('Creative',.7,1),('Creative',.85,1),('Creative',1,1)]:
 name=f'hotbar-ui-{mode}-{scale:g}-dpi{dpi}';private=directory/name;assert not private.exists(),'Fresh private directory required'
 report=ROOT/'validation'/f'{name}.json';previous=json.loads(report.read_bytes())['image'] if report.exists() else None
 log=directory/f'{name}.log';args=['--capture-hotbar-ui','--ui-scale',str(scale),'--capture-hotbar-dpi',str(dpi),'--save-dir',str(private)]
 if mode=='Creative':args.append('--creative')
 with log.open('w',encoding='utf8') as stream:
  subprocess.run([str(binary),*args],cwd=ROOT,env=env,stdout=stream,stderr=subprocess.STDOUT,timeout=55,check=True,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
 assert json.loads(report.read_bytes())['image']!=previous,'Stale capture report'
 subprocess.run([sys.executable,str(ROOT/'tools/check_hotbar_native.py'),'--report',str(report),'--save',str(private/f'{mode.lower()}-hotbar-course-42.server.json'),'--log',str(log)],cwd=ROOT,check=True)
 reports.append(json.loads((ROOT/'validation'/f'{name}-check.json').read_bytes()))
result=dict(cases=reports,hidden_GPU_captures=5,normal_input_and_save_after_runtime=True,physical_input_claimed=False,original_framebuffer_compared=False)
(ROOT/'validation/hotbar-native-report.json').write_text(json.dumps(result,indent=2)+'\n',encoding='utf8')
print(json.dumps(result,indent=2))
