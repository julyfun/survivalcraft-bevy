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
report = ROOT/'validation'/f'converters-native-{a.mode}-{a.locale}-dpi{a.dpi}.json'
assert not report.exists(), 'Preserve earlier native evidence before another replay'
env = os.environ.copy()
rustc = Path(subprocess.check_output(['rustup','which','rustc'], text=True).strip())
env['PATH'] = os.pathsep.join([str(binary.parent/'deps'),str(rustc.parent),env.get('PATH','')])
binary_sha = hashlib.sha256(binary.read_bytes()).hexdigest()
start = time.time()
logfile = directory.parent/f'{directory.name}.log'
with logfile.open('w', encoding='utf8') as log:
    proc = subprocess.Popen([str(binary),'--capture-converters','--capture-converters-dpi',str(a.dpi),'--locale',a.locale,'--save-dir',str(directory),'--mode',a.mode],
        cwd=ROOT,env=env,stdout=log,stderr=subprocess.STDOUT,
        creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
    try:
        proc.wait(timeout=270)
    finally:
        if proc.poll() is None:
            proc.terminate()
            proc.wait(timeout=5)
assert proc.returncode == 0, logfile.read_text(encoding='utf8')[-5000:]
assert report.stat().st_mtime >= start
native = json.loads(report.read_bytes())
states=native['states']


import gzip
source=json.loads(gzip.decompress((ROOT/'tests/fixtures/converters24/reference.json.gz').read_bytes()))
rig=next(r for r in source['networks'] if r['mode']=='converters' and r['wire_id']==153 and r['rotation']==0)
def levels(mask):
    f=next(f for f in rig['frames'] if f['frame']<80 and f['frame']%5==4 and f['mask']==mask)
    return [(f['values'][i]>>17)&15 for i in rig['lamps']]
masks=[n^(n>>1) for n in range(16)]+[0,1,3,7,15,15,15]
assert len(states)==23 and [r['stage'] for r in states]==list(range(23))
assert [r['mask'] for r in states]==masks and [r['levels'] for r in states]==[levels(m) for m in masks]
assert all(r['tick']>r['snapshot_after_save'] and r['render']['ready'] for r in states)
assert all(r['inventory']==states[0]['inventory'] for r in states)
assert not native['physical_input_claimed'] and not native['post_runtime_authority_or_camera_writes'] and native['normal_walk_to_other_side']
assert states[0]['camera_position'][2]>3 and states[21]['camera_position'][2]<-3
assert abs(states[21]['camera_position'][0]-states[0]['camera_position'][0])<.05
for r in states:assert r['words']==[180,181|((8+(r['stage']==22))<<14),153]
images=[]
for r in states:
    path=ROOT/'validation'/r['image'];assert path.stat().st_mtime>=start
    image=Image.open(path).convert('RGB');assert image.size==(1180,720) and len(image.getcolors(2000000))>1000
    images.append(dict(file=r['image'],sha256=hashlib.sha256(path.read_bytes()).hexdigest()))
saved=json.loads(next(directory.glob('*.server.json')).read_bytes())
assert saved['version']==SAVE_VERSION and 'electric_memory' not in saved
check=dict(binary_sha256=binary_sha,states=23,images=images,save_snapshot_barriers=23,source_gray_combinations=16,four_separate_outputs=True,normal_walk_around_wall=True,normal_adc_rotation=True,inventory_unchanged=True,renderer_ran=True,pixel_parity_claimed=False)
report.with_name(report.stem+'-check.json').write_text(json.dumps(check,indent=2)+'\n',encoding='utf8');print(json.dumps(check))
