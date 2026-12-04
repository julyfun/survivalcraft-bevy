"""Run the disconnected menu/create/save/load/switch flow in a hidden native window."""
from protocol_version import SAVE_VERSION
import argparse, hashlib, json, os, subprocess
from pathlib import Path
from render_evidence import read_samples, compact_report
from PIL import Image

ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary',type=Path,required=True)
p.add_argument('--save-dir',type=Path,required=True)
p.add_argument('--locale',choices=['en-US','zh-CN'],default='en-US')
p.add_argument('--entry-readiness',action='store_true')
a=p.parse_args();binary=a.binary.resolve();directory=a.save_dir.resolve()
assert not directory.exists(), 'Use a fresh private save directory'
assert ROOT/'target' in directory.parents, 'Native acceptance belongs under target/'
directory.parent.mkdir(parents=True,exist_ok=True)
env=os.environ.copy();rustc=Path(subprocess.check_output(['rustup','which','rustc'],text=True).strip())
env['PATH']=str(binary.parent/'deps')+os.pathsep+str(rustc.parent)+os.pathsep+env.get('PATH','')
if os.name=='nt':env.setdefault('WGPU_BACKEND','dx12')
sha=hashlib.sha256(binary.read_bytes()).hexdigest()
prefix='entry-world-menu' if a.entry_readiness else 'world-menu'
report_path=ROOT/'validation'/f'{prefix}-native-{a.locale}.json'
old=report_path.read_bytes() if report_path.exists() else None
log=directory.parent/f'{directory.name}.log'
with log.open('w',encoding='utf8') as stream:
    subprocess.run([str(binary),'--capture-entry-world-menu' if a.entry_readiness else '--capture-world-menu','--save-dir',str(directory),'--locale',a.locale],cwd=ROOT,env=env,stdout=stream,stderr=subprocess.STDOUT,check=True,timeout=160,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
assert report_path.read_bytes()!=old, 'Stale native report'
report=json.loads(report_path.read_bytes());assert report['ordinary_picking_and_keyboard_events']
if a.entry_readiness: report['render_samples']=read_samples(report,report_path)
assert not report['physical_input_claimed'] and not report['core_session_or_camera_injection']
assert report['worlds']==2 and len(report['images'])==10
images=[]
for name,filename in report['images'].items():
    path=ROOT/'validation'/filename
    with Image.open(path) as image:
        assert image.size==(1180,720)
        assert len(image.convert('RGB').getcolors(1_000_000) or [])>100, 'Empty framebuffer'
    images.append(dict(name=name,file=filename,sha256=hashlib.sha256(path.read_bytes()).hexdigest()))
saves=[]
for subdirectory,name,mode,seed,text in [('World','Menu Alpha','Harmless',1552,'42'),('World1','Menu Beta','Creative',0,'0')]:
    path=directory/'Worlds'/subdirectory/'world.server.json';saved=json.loads(path.read_bytes())
    assert saved['version']==SAVE_VERSION and saved['world_rules']['name']==name and saved['world_rules']['mode']==mode
    assert saved['world_settings']['WorldName']==name and saved['world_settings']['WorldSeedString']==text
    assert saved['seed']==seed and len(saved['players'])==1
    owner=saved['players'][str(saved['local_owner'])]
    assert owner['view']['inventory']['creative']==(mode=='Creative')
    assert owner['view']['acknowledged']>2
    saves.append(dict(name=name,mode=mode,seed=seed,players=len(saved['players']),sha256=hashlib.sha256(path.read_bytes()).hexdigest()))
assert not list(directory.glob('*.server.json')), 'Menu opened a default world'
assert hashlib.sha256(binary.read_bytes()).hexdigest()==sha
check=dict(binary_sha256=sha,locale=a.locale,images=images,saves=saves,physical_input_claimed=False,ordinary_picking_and_keyboard_events=True)
if a.entry_readiness:
    samples=report['render_samples'];entered=[];previous=False
    for s in samples:
        if s['playing'] and not previous: entered.append(s)
        previous=s['playing']
    assert [e['world'] for e in entered]==['Menu Alpha','Menu Alpha','Menu Beta']
    assert all(e['render']['ready'] for e in entered)
    assert len({e['render']['epoch'] for e in entered})==3
    assert not any(s['playing'] and s['render']['missing_pipelines'] for s in samples)
    check.update(entries=entered,render_readiness_samples=len(samples),stale_world_acknowledgement_used=False)
output=ROOT/'validation'/f'{prefix}-native-{a.locale}-check.json'
output.write_text(json.dumps(check,indent=2)+'\n',encoding='utf8')
if a.entry_readiness: compact_report(report_path,report)
print(json.dumps(check,indent=2))
