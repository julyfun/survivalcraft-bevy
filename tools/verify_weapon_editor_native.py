"""Original weapon panel course over ordinary native input and server snapshots."""
from protocol_version import SAVE_VERSION
import argparse,gzip,hashlib,json,os,subprocess
from pathlib import Path
from PIL import Image,ImageStat
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,required=True);p.add_argument('--save-dir',type=Path,required=True)
p.add_argument('--mode',choices=['Survival','Creative'],default='Survival');p.add_argument('--locale',choices=['en-US','zh-CN'],default='en-US');p.add_argument('--dpi',type=int,choices=[1,2],default=1);p.add_argument('--verify-existing',action='store_true')
a=p.parse_args();binary=a.binary.resolve();directory=a.save_dir.resolve();assert ROOT/'target' in directory.parents
assert directory.is_dir()if a.verify_existing else not directory.exists()
directory.parent.mkdir(parents=True,exist_ok=True);env=os.environ.copy();stdlib=subprocess.check_output(['rustc','--print','target-libdir'],text=True).strip();env['PATH']=os.pathsep.join([str(binary.parent/'deps'),stdlib,env.get('PATH','')]);env.setdefault('WGPU_BACKEND','dx12')
sha=hashlib.sha256(binary.read_bytes()).hexdigest();stem=f'weapon-editor-native-{a.mode}-{a.locale}-dpi{a.dpi}';path=ROOT/'validation'/f'{stem}.json';old=path.read_bytes()if path.exists()else None
if not a.verify_existing:
    with (directory.parent/f'{directory.name}.log').open('w',encoding='utf8')as stream:
        subprocess.run([str(binary),'--capture-weapon-editor-ui','--mode',a.mode,'--locale',a.locale,'--capture-weapon-editor-dpi',str(a.dpi),'--save-dir',str(directory)],cwd=ROOT,env=env,stdout=stream,stderr=subprocess.STDOUT,check=True,timeout=155,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt'else 0)
    assert path.read_bytes()!=old
log=(directory.parent/f'{directory.name}.log').read_text(encoding='utf8',errors='replace');assert 'Entity despawned:'not in log and 'panicked at'not in log
r=json.loads(path.read_bytes());source=json.loads(gzip.decompress((ROOT/'tests/fixtures/weapon-editor24/reference.json.gz').read_bytes()));course=next(c for c in source['courses']if c['creative']==(a.mode=='Creative'))
catalog=lambda code:{line.split('=',1)[0].strip():line.split('=',1)[1].strip()for line in (ROOT/f'assets/locales/{code}/ui.ftl').read_text(encoding='utf8').splitlines()if line.startswith('ui-weapon-')and '='in line}
english=catalog('en-US');local=catalog(a.locale);translated={v:local[k]for k,v in english.items()}
slots=lambda inv:[[s['value'],s['count']]if s['count']else[0,0]for s in inv['slots'][:26]]
assert [s['stage']for s in r['states']]==list(range(17)) and len(course['frames'])==17
for i,(actual,expected)in enumerate(zip(r['states'],course['frames'])):
    assert slots(actual['inventory'])==expected['slots'],(i,actual['inventory'],expected['slots'])
    assert actual['instruction']==(translated[expected['instruction']]if expected['instruction']else None),(i,actual['instruction'],expected['instruction'])
    assert actual['tick']>actual['snapshot_after_save']and actual['render']['ready']
    assert actual['personal_crafting']==r['states'][0]['personal_crafting']
    if 'pulling'in actual:assert actual['pulling']==(i in [1,3])and not actual['inventory_drag_visible']
assert not r['physical_input_claimed']and not r['post_runtime_inventory_or_core_writes']and r['normal_window_events_and_keyboard_adapter']
stored=json.loads(next(directory.glob('*.server.json')).read_bytes());actor=stored['players'][str(stored['local_owner'])];assert slots(actor['view']['inventory'])==course['frames'][-1]['slots'];assert stored['version']==SAVE_VERSION and stored['world_rules']['mode']==a.mode;assert all('crossbow_drag'not in p for p in stored['players'].values())
images=[];previews=[];assert len(r['images'])==11
for file in r['images']:
    image_path=ROOT/'validation'/file
    with Image.open(image_path)as image:
        assert image.size==(1180,720);roi=image.convert('RGB').crop((30,666,180,710));mean=ImageStat.Stat(roi).mean
        assert mean[0]-mean[2]>10 and len(roi.getcolors(1_000_000)or[])>50
        preview=image.convert('RGB').crop((350,270,525,455));colors=len(preview.getcolors(1_000_000)or[]);assert colors>100
        previews.append(hashlib.sha256(preview.tobytes()).hexdigest())
        title=image.convert('RGB').crop((325,188,555,219));assert sum(n for n,rgb in title.getcolors(1_000_000)if min(rgb)>130)>30
    images.append(dict(file=file,sha256=hashlib.sha256(image_path.read_bytes()).hexdigest()))
assert hashlib.sha256(binary.read_bytes()).hexdigest()==sha
assert previews[0]!=previews[1]and previews[0]==previews[2]and previews[3]!=previews[4]and previews[5]!=previews[6]
assert len(set(previews[7:]))==1
result=dict(binary_sha256=sha,mode=a.mode,locale=a.locale,dpi=a.dpi,source_states=17,source_differences=0,ordered_save_snapshot_barriers=17,images=images,
    initial_crossbow_draw=0,partial_release_resets=True,full_pull_latches_then_actual_bolt_load=True,ready_pull_and_wrong_ammo_blocked=True,bow_and_three_musket_loads=True,
    source_instructions_match=True,saved_inventory_matches_original=True,post_runtime_inventory_or_core_writes=False,physical_input_claimed=False,source_framebuffer_parity_claimed=False,
    pulling_and_no_outbound_drag_observed=all('pulling'in s for s in r['states']),no_stale_entity_commands=True,
    visible_preview_and_titles=True,preview_roi_sha256=previews,partial_full_loaded_views_change_and_release_resets=True)
(ROOT/'validation'/f'{stem}-check.json').write_text(json.dumps(result,indent=2)+'\n',encoding='utf8');print(json.dumps(dict(mode=a.mode,locale=a.locale,dpi=a.dpi,source_states=17,images=11)))
