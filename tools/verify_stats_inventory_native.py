"""Verify actual statistics hotbar UI against executed original traces and authority saves."""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import subprocess
from render_evidence import read_samples, compact_report
from PIL import Image, ImageStat

ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary',type=Path,required=True)
p.add_argument('--save-dir',type=Path,required=True)
p.add_argument('--mode',choices=['Survival','Creative'],default='Survival')
p.add_argument('--locale',choices=['en-US','zh-CN'],default='en-US')
p.add_argument('--dpi',type=int,choices=[1,2],default=1)
p.add_argument('--entry-readiness',action='store_true',help='Use separate render-readiness evidence names')
p.add_argument('--verify-existing',action='store_true',help='Recheck an already captured private run without launching it again')
a=p.parse_args();binary=a.binary.resolve();directory=a.save_dir.resolve()
assert ROOT/'target' in directory.parents
assert directory.is_dir() if a.verify_existing else not directory.exists()
directory.parent.mkdir(parents=True,exist_ok=True)
env=os.environ.copy();rustc=Path(subprocess.check_output(['rustup','which','rustc'],text=True).strip())
env['PATH']=os.pathsep.join([str(binary.parent/'deps'),str(rustc.parent),env.get('PATH','')]);env.setdefault('WGPU_BACKEND','dx12')
sha=hashlib.sha256(binary.read_bytes()).hexdigest();stem=f'{"entry-readiness" if a.entry_readiness else "stats-inventory"}-native-{a.mode}-{a.locale}-dpi{a.dpi}'
path=ROOT/'validation'/f'{stem}.json';old=path.read_bytes() if path.exists() else None
if not a.verify_existing:
    with (directory.parent/f'{directory.name}.log').open('w',encoding='utf8') as stream:
        subprocess.run([str(binary),'--capture-entry-readiness' if a.entry_readiness else '--capture-stats-inventory-ui','--mode',a.mode,'--locale',a.locale,'--capture-stats-inventory-dpi',str(a.dpi),'--save-dir',str(directory)],
                       cwd=ROOT,env=env,stdout=stream,stderr=subprocess.STDOUT,timeout=125,check=True,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
    assert path.read_bytes()!=old
report=json.loads(path.read_bytes());creative=a.mode=='Creative'
if a.entry_readiness: report['render_samples']=read_samples(report,path)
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
if a.entry_readiness:
    assert all(s['save_barrier_snapshot_tick'] is not None and s['tick']>s['save_barrier_snapshot_tick'] for s in states[:18])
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
entry_images=[]
if a.entry_readiness:
    samples=report['render_samples']
    assert samples and any(s['page']=='Loading' for s in samples)
    assert not any(s['playing'] and s['render']['missing_pipelines'] for s in samples),'Playing during terrain pipeline compilation'
    # Later opening a model preview can enqueue its own new pipeline. The entry
    # gate covers work queued before uncovering; terrain must remain drawable.
    assert all(s['render']['cpu_ready'] and s['render']['gpu_meshes']==9 and s['render']['material_ready'] and s['render']['view_found'] and s['render']['missing_pipelines']==0 for s in report['states']+report['previews'])
    entry_images=report['entry_images']
    first=[i for i in entry_images if i['name']=='first-play']
    assert len(first)==1 and first[0]['playing'] and first[0]['render']['ready']
    assert first[0]['render']['pending_compute_pipelines']==first[0]['render']['pending_render_pipelines']==0
    for i in entry_images:
        if i['name']=='loading': assert i['page']=='Loading' and not i['playing'] and i['render']['missing_pipelines']>0
images=[]
for entry in report['images']+entry_images:
    image_path=ROOT/'validation'/entry['file']
    with Image.open(image_path) as image:
        assert image.size==tuple(report['physical_size'])==(1180,720)
        if entry.get('name')!='loading': assert sum(ImageStat.Stat(image.convert('RGB')).mean)>10
        if a.entry_readiness and entry.get('name')!='loading':
            # Fixed private-course ground outside every inventory/dialog panel.
            # The three historical sky-only frames fail both independent gates.
            roi=image.convert('RGB').crop((30,666,180,710));mean=ImageStat.Stat(roi).mean
            assert mean[0]-mean[2]>10 and len(roi.getcolors(1_000_000)or[])>50,('Terrain absent',entry)
    images.append(dict(**entry,sha256=hashlib.sha256(image_path.read_bytes()).hexdigest()))
assert hashlib.sha256(binary.read_bytes()).hexdigest()==sha
result=dict(binary_sha256=sha,mode=a.mode,locale=a.locale,dpi=a.dpi,source_frames=len(trace['frames']),source_differences=0,
            images=images,source_split_dialog_and_panel_boundaries=True,normal_drag_to_world_and_Q=True,save_acknowledged=True,
            hidden_crafting_unchanged=True,post_runtime_core_inventory_or_camera_writes=False,physical_input_claimed=False,original_framebuffer_compared=False)
if a.entry_readiness:
    result.update(render_readiness_samples=len(samples),playing_before_pipeline_ready=False,first_uncovered_frame_ready=True,ordered_save_and_subsequent_snapshot_barriers=18,
                  first_cpu_ready_seconds=next(s['time'] for s in samples if s['render']['cpu_ready']),
                  first_play_seconds=next(s['time'] for s in samples if s['playing']),entry_images=len(entry_images),
                  terrain_visible_in_every_uncovered_screenshot=True,terrain_roi=[30,666,180,710],
                  material_ready_while_compute_pending_samples=sum(s['render']['cpu_ready'] and not s['render']['missing_pipelines'] and s['render']['pending_compute_pipelines']>0 for s in samples),
                  compute_pending_labels=sorted({label for s in samples if s['render']['pending_compute_pipelines'] for label in s['render']['pending_labels']}))
(ROOT/'validation'/f'{stem}-check.json').write_text(json.dumps(result,indent=2)+'\n',encoding='utf8')
if a.entry_readiness: compact_report(path,report)
print(json.dumps(dict(mode=a.mode,locale=a.locale,dpi=a.dpi,source_frames=len(trace['frames']),images=len(images),save_acknowledged=True)))
