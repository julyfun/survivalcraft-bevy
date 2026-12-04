"""Run one functional hidden native replay against a fresh private world."""
from protocol_version import SAVE_VERSION
import argparse
import hashlib
import json
import os
from pathlib import Path
from PIL import Image
import subprocess
import time

ROOT = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary', type=Path, required=True)
p.add_argument('--save-dir', type=Path, required=True)
p.add_argument('--mode', choices=['Survival', 'Creative'], default='Survival')
p.add_argument('--locale',choices=['en-US','zh-CN'],default='en-US')
p.add_argument('--dpi',type=int,choices=[1,2],default=1)
a = p.parse_args()
binary, directory = a.binary.resolve(), a.save_dir.resolve()
assert directory.is_relative_to(ROOT/'target') and not directory.exists()
directory.parent.mkdir(parents=True, exist_ok=True)
report = ROOT/'validation'/f'eggs-native-{a.mode}-{a.locale}-dpi{a.dpi}.json'
assert not any((ROOT/'validation').glob(report.stem+'*')), 'Preserve earlier native evidence before another replay'
env = os.environ.copy()
rustc = Path(subprocess.check_output(['rustup','which','rustc'], text=True).strip())
env['PATH'] = os.pathsep.join([str(binary.parent/'deps'),str(rustc.parent),env.get('PATH','')])
binary_sha = hashlib.sha256(binary.read_bytes()).hexdigest()
start = time.time()
logfile = directory.parent/f'{directory.name}.log'
with logfile.open('w', encoding='utf8') as log:
    proc = subprocess.Popen([str(binary),'--capture-eggs','--capture-eggs-dpi',str(a.dpi),'--locale',a.locale,'--save-dir',str(directory),'--mode',a.mode],
        cwd=ROOT,env=env,stdout=log,stderr=subprocess.STDOUT,
        creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
    try:
        proc.wait(timeout=240)
    finally:
        if proc.poll() is None:
            proc.terminate()
            proc.wait(timeout=5)
assert proc.returncode == 0, logfile.read_text(encoding='utf8')[-5000:]
assert report.stat().st_mtime >= start
native = json.loads(report.read_bytes())
states=native['states']


assert len(states)==7 and not native['post_runtime_authority_or_camera_writes']
assert native['normal_input_adapter'] and native['ordinary_mouse_aim_throw_and_walk'] and not native['physical_input_claimed']
laid=118|(35<<18)|(2<<14)
for stage,r in enumerate(states):
    assert r['stage']==stage and r['tick']>r['snapshot_after_save'] and r['render']['ready']
    assert any(c['id']==1793469 and c['model']=='Ostrich' for c in r['creatures'])
assert any(p['value']==laid and not p['removed'] for p in states[0]['pickables'])
assert states[1]['aim']['slot']==0
assert len(states[2]['creatures'])==2 and states[2]['ranged']['attacks']==1
assert any(p['value']==laid and not p['removed'] for p in states[3]['pickables'])
assert any(s['value']==laid and s['count']>0 for s in states[4]['inventory']['slots'])
assert states[5]['aim']['slot']==1 and states[5]['selected']==1
assert len(states[6]['creatures'])==2 and states[6]['ranged']['attacks']==2 and not states[6]['projectiles']
images=[]
for r in states:
    path=ROOT/'validation'/r['image'];assert path.stat().st_mtime>=start
    image=Image.open(path).convert('RGB');assert image.size==(1180,720) and len(image.getcolors(2000000))>1000
    images.append(dict(file=r['image'],sha256=hashlib.sha256(path.read_bytes()).hexdigest()))
saved=json.loads(next(directory.glob('*.server.json')).read_bytes())
assert saved['version']==SAVE_VERSION and saved['next_creature']==1793471
assert saved['blast']['state']['egg_random'] and saved['blast']['state']['throw_random']
check=dict(binary_sha256=binary_sha,states=7,images=images,save_snapshot_barriers=7,normal_active_input_only=True,raw_throw_hatched=True,natural_laying_and_walking_pickup=True,cooked_throw_did_not_hatch=True,renderer_ran=True,pixel_parity_claimed=False)
report.with_name(report.stem+'-check.json').write_text(json.dumps(check,indent=2)+'\n',encoding='utf8');print(json.dumps(check))
