"""Verify actual statistics hotbar UI against executed original traces and authority saves."""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import subprocess
from PIL import Image, ImageStat

ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary',type=Path,required=True)
p.add_argument('--save-dir',type=Path,required=True)
p.add_argument('--mode',choices=['Survival','Creative'],default='Survival')
p.add_argument('--locale',choices=['en-US','zh-CN'],default='en-US')
p.add_argument('--dpi',type=int,choices=[1,2],default=1)
a=p.parse_args();binary=a.binary.resolve();directory=a.save_dir.resolve()
assert not directory.exists() and ROOT/'target' in directory.parents
directory.parent.mkdir(parents=True,exist_ok=True)
env=os.environ.copy();rustc=Path(subprocess.check_output(['rustup','which','rustc'],text=True).strip())
env['PATH']=os.pathsep.join([str(binary.parent/'deps'),str(rustc.parent),env.get('PATH','')]);env.setdefault('WGPU_BACKEND','dx12')
sha=hashlib.sha256(binary.read_bytes()).hexdigest();stem=f'stats-inventory-native-{a.mode}-{a.locale}-dpi{a.dpi}'
path=ROOT/'validation'/f'{stem}.json';old=path.read_bytes() if path.exists() else None
with (directory.parent/f'{directory.name}.log').open('w',encoding='utf8') as stream:
    subprocess.run([str(binary),'--capture-stats-inventory-ui','--mode',a.mode,'--locale',a.locale,'--capture-stats-inventory-dpi',str(a.dpi),'--save-dir',str(directory)],
                   cwd=ROOT,env=env,stdout=stream,stderr=subprocess.STDOUT,timeout=125,check=True,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
assert path.read_bytes()!=old
report=json.loads(path.read_bytes());creative=a.mode=='Creative'
assert report['normal_window_events_and_keyboard_adapter'] and not report['physical_input_claimed'] and not report['post_runtime_core_inventory_or_camera_writes'] and report['save_acknowledged']
reference=json.loads(gzip.decompress((ROOT/'tests/fixtures/stats-inventory24/reference.json.gz').read_bytes()))
trace=next(t for t in reference['traces'] if t['creative']==creative)
states=report['states'];assert [s['stage'] for s in states]==list(range(19))
slots=lambda bag:[[s['value'],s['count']] if s['count'] else [0,0] for s in bag['slots'][:7]]
for expected,actual in zip(trace['frames'],states):
    assert slots(actual['inventory'])==expected['slots'],(expected['op'],slots(actual['inventory']),expected['slots'])
    assert actual['selected']==expected['active'],(expected['op'],actual['selected'],expected['active'])
    assert actual['split']==(expected['split'] if expected['has_split'] else None),(expected['op'],actual['split'])
    assert actual['personal_crafting']==states[0]['personal_crafting'],'Hidden crafting changed'
assert states[11]['dialog'] and not states[12]['dialog'] and states[14]['page']=='Craft' and states[15]['page']=='Stats'
assert [s['stage'] for s in report['previews']]==[6,7,10,16]
for actual in report['previews']:
    expected_count=trace['frames'][actual['stage']]['drag_count'] if actual['stage']<15 else (9999 if creative else 1)
    assert actual['drag']['visible'] and actual['drag']['count']==expected_count,(actual['stage'],actual['drag'])
    assert actual['page']=='Stats' and not actual['dialog']
save=next(directory.glob('*.server.json'));stored=json.loads(save.read_bytes());actor=stored['players'][str(stored['local_owner'])]
assert slots(actor['view']['inventory'])==slots(states[-1]['inventory'])
assert actor['view']['inventory']['slots'][4]['count']==actor['view']['inventory']['slots'][1]['count']==0
assert actor['view']['personal_crafting']==states[0]['personal_crafting']
items=[i for i in stored['pickables']['items'] if not i['removed']]
assert sorted((i['value'],i['count']) for i in items)==[(3,1 if creative else 2),(9,1)]
assert 'inspecting_stats' not in actor
assert len(report['images'])==22
images=[]
for entry in report['images']:
    image_path=ROOT/'validation'/entry['file']
    with Image.open(image_path) as image:
        assert image.size==tuple(report['physical_size'])==(1180,720)
        assert sum(ImageStat.Stat(image.convert('RGB')).mean)>10
    images.append(dict(**entry,sha256=hashlib.sha256(image_path.read_bytes()).hexdigest()))
assert hashlib.sha256(binary.read_bytes()).hexdigest()==sha
result=dict(binary_sha256=sha,mode=a.mode,locale=a.locale,dpi=a.dpi,source_frames=len(trace['frames']),source_differences=0,
            images=images,source_split_dialog_and_panel_boundaries=True,normal_drag_to_world_and_Q=True,save_acknowledged=True,
            hidden_crafting_unchanged=True,post_runtime_core_inventory_or_camera_writes=False,physical_input_claimed=False,original_framebuffer_compared=False)
(ROOT/'validation'/f'{stem}-check.json').write_text(json.dumps(result,indent=2)+'\n',encoding='utf8')
print(json.dumps(dict(mode=a.mode,locale=a.locale,dpi=a.dpi,source_frames=len(trace['frames']),images=len(images),save_acknowledged=True)))
