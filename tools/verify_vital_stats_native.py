"""Hidden native statistics UI replay with ordinary keyboard/picking events."""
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
p.add_argument('--locale',choices=['en-US','zh-CN'],default='en-US')
p.add_argument('--mode',choices=['Survival','Creative'],default='Survival')
a=p.parse_args();binary=a.binary.resolve();directory=a.save_dir.resolve()
assert not directory.exists() and ROOT/'target' in directory.parents
directory.parent.mkdir(parents=True,exist_ok=True)
env=os.environ.copy();rustc=Path(subprocess.check_output(['rustup','which','rustc'],text=True).strip())
env['PATH']=os.pathsep.join([str(binary.parent/'deps'),str(rustc.parent),env.get('PATH','')]);env.setdefault('WGPU_BACKEND','dx12')
sha=hashlib.sha256(binary.read_bytes()).hexdigest()
report_path=ROOT/'validation'/f'vital-stats-native-{a.mode}-{a.locale}.json'
old=report_path.read_bytes() if report_path.exists() else None
log=directory.parent/f'{directory.name}.log'
with log.open('w',encoding='utf8') as stream:
    subprocess.run([str(binary),'--capture-vital-stats-ui','--mode',a.mode,'--save-dir',str(directory),'--locale',a.locale],cwd=ROOT,env=env,stdout=stream,stderr=subprocess.STDOUT,timeout=125,check=True,
                   creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
assert report_path.read_bytes()!=old
report=json.loads(report_path.read_bytes())
assert report['save_acknowledged'] and not report['core_session_client_camera_mutation'] and not report['physical_input_claimed']
expected=['stats']+['topic-'+s for s in ['health','stamina','sleep','food','wetness','temperature','experience','strength','resilience','speed','hunger','insulation']]+['choked','death','respawn']
expected.insert(expected.index('topic-strength'),'topic-strength-top')
if a.locale=='en-US': expected.insert(expected.index('topic-health'),'topic-health-top')
assert [i['name'] for i in report['images']]==expected
assert next(s for s in report['states'] if s['name']=='topic-strength')['scroll_y']>0
images=[]
for entry in report['images']:
    path=ROOT/'validation'/entry['file']
    with Image.open(path) as image:
        assert image.size==(1180,720)
        assert sum(ImageStat.Stat(image.convert('RGB')).mean)>10,entry
    images.append(dict(name=entry['name'],file=entry['file'],sha256=hashlib.sha256(path.read_bytes()).hexdigest()))
save=next(directory.glob('*.server.json'));stored=json.loads(save.read_bytes())
actor=stored['players'][str(stored['local_owner'])]
assert actor['view']['health']==1. and actor['life']['death_time'] is None and actor['life']['cause']==''
assert 'inspecting_stats' not in actor and 'stats' not in actor['view']
assert hashlib.sha256(binary.read_bytes()).hexdigest()==sha
output=dict(binary_sha256=sha,locale=a.locale,mode=a.mode,images=images,source_event_adapter_only=True,physical_input_claimed=False,
            format=stored['version'],health=actor['view']['health'],elapsed=stored['elapsed'],save_acknowledged=True)
(ROOT/'validation'/f'vital-stats-native-{a.mode}-{a.locale}-check.json').write_text(json.dumps(output,indent=2)+'\n',encoding='utf8')
print(json.dumps(dict(mode=a.mode,locale=a.locale,images=len(images),binary_sha256=sha,save_acknowledged=True)))
