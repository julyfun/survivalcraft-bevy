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
report = ROOT/'validation'/f'random-feed-follow-native-{a.mode}-{a.locale}-dpi{a.dpi}.json'
assert not report.exists(), 'Preserve earlier native evidence before another replay'
env = os.environ.copy()
rustc = Path(subprocess.check_output(['rustup','which','rustc'], text=True).strip())
env['PATH'] = os.pathsep.join([str(binary.parent/'deps'),str(rustc.parent),env.get('PATH','')])
binary_sha = hashlib.sha256(binary.read_bytes()).hexdigest()
start = time.time()
logfile = directory.parent/f'{directory.name}.log'
with logfile.open('w', encoding='utf8') as log:
    proc = subprocess.Popen([str(binary),'--capture-random-feed','--capture-random-feed-dpi',str(a.dpi),'--locale',a.locale,'--save-dir',str(directory),'--mode',a.mode],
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


assert len(states)==3 and not native['post_runtime_authority_or_camera_writes']
assert native['normal_input_adapter'] and not native['physical_input_claimed']
for stage,r in enumerate(states):
    assert r['stage']==stage and r['tick']>r['snapshot_after_save'] and r['render']['ready']
    assert len(r['creatures'])==1 and r['creatures'][0]['model']=='Ostrich' and r['creatures'][0]['health']>0 and r['creatures'][0]['pose'] is not None
    assert not r['pickables'] and r['inventory']==states[0]['inventory']
assert native['ordinary_follow_walk']
assert __import__('math').dist(states[1]['camera_position'],states[1]['creatures'][0]['position'])<10
assert states[1]['head_pitch']<-.95 and states[1]['stationary_ticks']>=12 and states[1]['recent_footsteps']>=2
images=[]
for r in states:
    path=ROOT/'validation'/r['image'];assert path.stat().st_mtime>=start
    image=Image.open(path).convert('RGB');assert image.size==(1180,720) and len(image.getcolors(2000000))>1000
    images.append(dict(file=r['image'],sha256=hashlib.sha256(path.read_bytes()).hexdigest()))
saved=json.loads(next(directory.glob('*.server.json')).read_bytes())
assert saved['version']==SAVE_VERSION and 'electric_memory' not in saved
assert all(set(c['navigation']['random_feed'])=={'random'} and 'udder' not in c for c in saved['creatures'])
check=dict(binary_sha256=binary_sha,states=3,images=images,save_snapshot_barriers=3,normal_active_input_only=True,normal_ground_pecking=True,inventory_unchanged=True,renderer_ran=True,pixel_parity_claimed=False)
report.with_name(report.stem+'-check.json').write_text(json.dumps(check,indent=2)+'\n',encoding='utf8');print(json.dumps(check))
