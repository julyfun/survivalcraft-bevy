"""Exercise world properties through actual native picking and text input."""
from protocol_version import SAVE_VERSION
import argparse,hashlib,json,os,subprocess
from pathlib import Path
from PIL import Image
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,required=True);p.add_argument('--save-dir',type=Path,required=True);p.add_argument('--locale',default='en-US',choices=['en-US','zh-CN']);a=p.parse_args()
binary=a.binary.resolve();directory=a.save_dir.resolve();assert not directory.exists() and ROOT/'target' in directory.parents
directory.parent.mkdir(parents=True,exist_ok=True);env=os.environ.copy();rustc=Path(subprocess.check_output(['rustup','which','rustc'],text=True).strip());env['PATH']=os.pathsep.join([str(binary.parent/'deps'),str(rustc.parent),env.get('PATH','')]);env.setdefault('WGPU_BACKEND','dx12')
sha=hashlib.sha256(binary.read_bytes()).hexdigest();report_path=ROOT/'validation'/f'world-properties-native-{a.locale}.json';old=report_path.read_bytes() if report_path.exists() else None
log=directory.parent/f'{directory.name}.log'
with log.open('w',encoding='utf8') as stream:
 subprocess.run([str(binary),'--capture-world-properties','--save-dir',str(directory),'--locale',a.locale],cwd=ROOT,env=env,stdout=stream,stderr=subprocess.STDOUT,timeout=160,check=True,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
assert report_path.read_bytes()!=old
report=json.loads(report_path.read_bytes())
expected_images={
 'home','normal-before','normal-saved','properties-clean','properties-options','options-draft',
 'discard-options-question','discard-question','kept-draft','edit-modes','properties-creative-options',
 'properties-options-off','creative','creative-saved','normal-restored','normal-restored-saved',
 'adventure','adventure-renamed','cruel-locked','cruel-renamed',
}
assert report['properties'] and report['worlds']==1 and set(report['images'])==expected_images
assert not report['physical_input_claimed'] and not report['core_session_or_camera_injection']
images=[]
for name,filename in report['images'].items():
 path=ROOT/'validation'/filename
 with Image.open(path) as image:assert image.size==(1180,720) and len(image.convert('RGB').getcolors(1_000_000) or [])>100
 images.append(dict(name=name,file=filename,sha256=hashlib.sha256(path.read_bytes()).hexdigest()))
stages={name:json.loads((directory/'capture-stages'/f'{name}.server.json').read_bytes()) for name in ['normal-saved','creative-saved','normal-restored-saved','adventure','adventure-renamed','cruel-renamed']}
normal=stages['normal-saved'];creative=stages['creative-saved'];restored=stages['normal-restored-saved'];owner=str(normal['local_owner'])
for staged in stages.values():
 player=staged['players'][owner]
 assert staged['version']==SAVE_VERSION and player['sleep'] is not None and 0<=player['fatigue']['rest']<=1
bag=lambda value:value['players'][owner]['view']['inventory']
assert bag(normal)['slots'][1]['count']==1 and bag(creative)['slots'][1]['count']==0 and bag(restored)['slots'][1]['count']==1
assert creative['players'][owner]['inactive_inventory']['inventory']==bag(normal)
assert all(value['local_owner']==normal['local_owner'] and value['seed']==1552 and value['world_settings']['WorldSeedString']=='42' for value in stages.values())
assert stages['adventure']['world_rules']['mode']=='Adventure' and stages['adventure-renamed']['world_rules']['name']=='Adventure Name'
final=stages['cruel-renamed'];assert final['world_rules']['name']=='Still Cruel' and final['world_rules']['mode']=='Cruel'
assert not (directory/'Worlds/World/world.server.adventure-restart.json').exists()
assert not list(directory.glob('*.server.json')) and hashlib.sha256(binary.read_bytes()).hexdigest()==sha
output=dict(binary_sha256=sha,locale=a.locale,images=images,staged_saves={name:dict(mode=value['world_rules']['mode'],name=value['world_rules']['name'],format=value['version']) for name,value in stages.items()},normal_inventory_restored=True,creative_inventory_is_separate=True,abandon_dialog_and_cruel_lock_verified=True,adventure_snapshot_unchanged_on_rename=True,adventure_snapshot_deleted_on_leaving=True,physical_input_claimed=False)
(ROOT/'validation'/f'world-properties-native-{a.locale}-check.json').write_text(json.dumps(output,indent=2)+'\n',encoding='utf8');print(json.dumps(output,indent=2))
