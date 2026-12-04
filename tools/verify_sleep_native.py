"""Hidden native sleep UI/GPU replay, followed by inspection of the real saved world."""
from protocol_version import SAVE_VERSION
import argparse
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
p.add_argument('--kind',choices=['manual','forced','open'],required=True)
p.add_argument('--locale',choices=['en-US','zh-CN'],default='en-US')
a=p.parse_args();binary=a.binary.resolve();directory=a.save_dir.resolve()
assert not directory.exists() and ROOT/'target' in directory.parents
directory.parent.mkdir(parents=True,exist_ok=True)
env=os.environ.copy();rustc=Path(subprocess.check_output(['rustup','which','rustc'],text=True).strip())
env['PATH']=os.pathsep.join([str(binary.parent/'deps'),str(rustc.parent),env.get('PATH','')]);env.setdefault('WGPU_BACKEND','dx12')
sha=hashlib.sha256(binary.read_bytes()).hexdigest()
report_path=ROOT/'validation'/f'sleep-native-{a.kind}-{a.locale}.json';old=report_path.read_bytes() if report_path.exists() else None
log=directory.parent/f'{directory.name}.log'
with log.open('w',encoding='utf8') as stream:
    subprocess.run([str(binary),'--capture-sleep-ui',a.kind,'--save-dir',str(directory),'--locale',a.locale],cwd=ROOT,env=env,stdout=stream,stderr=subprocess.STDOUT,timeout=125,check=True,
                   creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
assert report_path.read_bytes()!=old
report=json.loads(report_path.read_bytes());assert report['save_acknowledged'] and not report['core_session_client_camera_mutation'] and not report['physical_input_claimed']
assert report['kind']==a.kind and report['locale']==a.locale
expected={'manual':['awake','body','falling-asleep','asleep','awake-again'],'forced':['unconscious','recovered'],'open':['awake','body','no-shelter']}[a.kind]
assert [image['name'] for image in report['images']]==expected
images=[]
awake_mean = None
for entry in report['images']:
    path=ROOT/'validation'/entry['file']
    with Image.open(path) as image:
        assert image.size==(1180,720)
        rgb=image.convert('RGB');mean=sum(ImageStat.Stat(rgb).mean)/3
        if entry['name']=='awake':awake_mean=mean
        if entry['name']=='falling-asleep':assert mean < awake_mean*.95,(entry,mean,awake_mean)
        if entry['name'] in ['asleep','unconscious']:
            assert mean<15 and entry['lit_pixels']>100,(entry,mean)
            assert entry['floating_pixels']>=30 and entry['caption_pixels']>=30,entry
            caption_x=[x for y in range(655,710) for x in range(118,1062) if max(rgb.getpixel((x,y)))>30]
            assert abs((min(caption_x)+max(caption_x))/2-590)<12,(entry,min(caption_x),max(caption_x))
        else:assert mean>10,(entry,mean)
    images.append(dict(name=entry['name'],file=entry['file'],sha256=hashlib.sha256(path.read_bytes()).hexdigest()))
save=next(directory.glob('*.server.json'));stored=json.loads(save.read_bytes());owner=str(stored['local_owner']);actor=stored['players'][owner]
assert stored['version']==SAVE_VERSION and actor['sleep']['start'] is None
if a.kind=='open':
    assert actor['sleep_statistics']['went']==0 and actor.get('personal_spawn') is None
else:
    assert actor['sleep_statistics']['went']==1 and actor['sleep_statistics']['slept']>10
    assert actor['personal_spawn'] is not None and abs(actor['personal_spawn'][0]-.5)<.01
    assert abs(actor['personal_spawn'][1]-65.1)<.001
    assert actor['view']['health']>.61
    if a.kind=='forced':assert actor['sleep_statistics']['slept']>180 and not actor['sleep']['manual']
assert hashlib.sha256(binary.read_bytes()).hexdigest()==sha
output=dict(binary_sha256=sha,locale=a.locale,kind=a.kind,images=images,source_event_adapter_only=True,physical_input_claimed=False,
            format=stored['version'],sleep_statistics=actor['sleep_statistics'],personal_spawn=actor.get('personal_spawn'),elapsed=stored['elapsed'],save_acknowledged=True)
(ROOT/'validation'/f'sleep-native-{a.kind}-{a.locale}-check.json').write_text(json.dumps(output,indent=2)+'\n',encoding='utf8');print(json.dumps(output,indent=2))
