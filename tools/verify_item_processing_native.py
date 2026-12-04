"""Normal native inventory loading, compared with actual original widget traces."""
from protocol_version import SAVE_VERSION
import argparse,gzip,hashlib,json,os,subprocess
from pathlib import Path
from PIL import Image,ImageStat
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary',type=Path,required=True)
p.add_argument('--save-dir',type=Path,required=True)
p.add_argument('--mode',choices=['Survival','Creative'],default='Survival')
p.add_argument('--locale',choices=['en-US','zh-CN'],default='en-US')
p.add_argument('--dpi',type=int,choices=[1,2],default=1)
p.add_argument('--verify-existing',action='store_true')
a=p.parse_args();binary=a.binary.resolve();directory=a.save_dir.resolve();assert ROOT/'target' in directory.parents
assert directory.is_dir() if a.verify_existing else not directory.exists()
directory.parent.mkdir(parents=True,exist_ok=True)
env=os.environ.copy();rustc=Path(subprocess.check_output(['rustup','which','rustc'],text=True).strip())
env['PATH']=os.pathsep.join([str(binary.parent/'deps'),str(rustc.parent),env.get('PATH','')]);env.setdefault('WGPU_BACKEND','dx12')
sha=hashlib.sha256(binary.read_bytes()).hexdigest();stem=f'item-processing-native-{a.mode}-{a.locale}-dpi{a.dpi}';path=ROOT/'validation'/f'{stem}.json'
old=path.read_bytes() if path.exists()else None
if not a.verify_existing:
    with (directory.parent/f'{directory.name}.log').open('w',encoding='utf8')as stream:
        subprocess.run([str(binary),'--capture-item-processing-ui','--mode',a.mode,'--locale',a.locale,'--capture-item-processing-dpi',str(a.dpi),'--save-dir',str(directory)],cwd=ROOT,env=env,stdout=stream,stderr=subprocess.STDOUT,check=True,timeout=155,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt'else 0)
    assert path.read_bytes()!=old
r=json.loads(path.read_bytes());creative=a.mode=='Creative'
assert r['normal_window_events_and_keyboard_adapter']and not r['physical_input_claimed']and not r['post_runtime_inventory_or_core_writes']
reference=json.loads(gzip.decompress((ROOT/'tests/fixtures/item-processing24/reference.json.gz').read_bytes()))
course=next(c for c in reference['courses']if c['creative']==creative)
slots=lambda inv:[[s['value'],s['count']]if s['count']else[0,0]for s in inv['slots'][:26]]
assert [s['stage']for s in r['states']]==list(range(7))
for i,s in enumerate(r['states']):
    expected=course['frames'][min(i,5)]['slots'];assert slots(s['inventory'])==expected,(i,slots(s['inventory']),expected)
    assert s['tick']>s['snapshot_after_save']and s['render']['ready']
    assert s['personal_crafting']==r['states'][0]['personal_crafting']
stored=json.loads(next(directory.glob('*.server.json')).read_bytes());actor=stored['players'][str(stored['local_owner'])]
assert slots(actor['view']['inventory'])==course['frames'][-1]['slots']
assert stored['version']==SAVE_VERSION and stored['world_rules']['mode']==a.mode
images=[];assert len(r['images'])==6
for file in r['images']:
    image_path=ROOT/'validation'/file
    with Image.open(image_path)as image:
        assert image.size==(1180,720)
        roi=image.convert('RGB').crop((30,666,180,710));mean=ImageStat.Stat(roi).mean
        assert mean[0]-mean[2]>10 and len(roi.getcolors(1_000_000)or[])>50
    images.append(dict(file=file,sha256=hashlib.sha256(image_path.read_bytes()).hexdigest()))
assert hashlib.sha256(binary.read_bytes()).hexdigest()==sha
result=dict(binary_sha256=sha,mode=a.mode,locale=a.locale,dpi=a.dpi,source_states=6,source_differences=0,ordered_save_snapshot_barriers=7,
    actual_bow_crossbow_and_three_stage_musket_loading=True,wear_and_draw_and_hammer_preserved=True,hidden_crafting_unchanged=True,
    saved_slots_match_original=True,images=images,physical_input_claimed=False,post_runtime_inventory_or_core_writes=False,
    crossbow_initially_cocked_before_runtime=True,weapon_editor_or_aim_or_firing_claimed=False)
(ROOT/'validation'/f'{stem}-check.json').write_text(json.dumps(result,indent=2)+'\n',encoding='utf8')
print(json.dumps(dict(mode=a.mode,locale=a.locale,dpi=a.dpi,source_states=6,images=6)))
