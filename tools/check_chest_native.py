"""Check real GPU slot layout, production event replay, saved slots and actual UI audio sinks."""
from protocol_version import SAVE_VERSION
import argparse,hashlib,json,struct,wave
from pathlib import Path
from PIL import Image
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--save',type=Path,required=True);p.add_argument('--log',type=Path,required=True);p.add_argument('--report',type=Path,default=ROOT/'validation/chest-native-report.json');p.add_argument('--output',type=Path,default=ROOT/'validation/chest-native-check-report.json');a=p.parse_args()
log=a.log.read_text(encoding='utf8',errors='replace')
for forbidden in ['panicked at','ICU4X data error','Validation Error','Localization ui-','No segmentation model']:assert forbidden not in log,forbidden
r=json.loads(a.report.read_bytes());states=r['states']
assert r['scripted_gpu_and_window_event_replay'] and not r['physical_input_claimed'] and r['initialization_before_runtime'] and not r['post_runtime_inventory_or_core_injection'] and r['saved']
assert [s['stage'] for s in states]==list(range(8))
assert r['native_cursor_grab']=='None'
width,height=r.get('physical_size',[1180,720]);ui_scale=r.get('ui_scale');scale=1.
if ui_scale is not None:
 target=850/ui_scale;scale=min(width/target,height/(target*9/16))
for s in states:
 cells={c['index']:c for c in s['visible_cells']};visible=s['inventory']['visible'];assert len(s['visible_cells'])==len(cells)==32+visible
 assert set(cells)==set(range(visible))|set(range(10,42))
 assert all(all(abs(x-72*scale)<=1.01 for x in cells[i]['size']) for i in range(10,42))
 # Source XML grids at (12,52) and (306,52) inside the centered 614x382 panel.
 for first,left in [(26,12),(10,306)]:
  for row in range(4):
   for col in range(4):
    expected=[(width-614*scale)/2+(left+36+col*72)*scale,(height-382*scale)/2+(52+36+row*72)*scale]
    assert all(abs(x-y)<=1.01 for x,y in zip(cells[first+row*4+col]['center'],expected))
 total=s['inventory']['slots'][0]['count']+sum(x['count'] for x in s['chest']['slots']);assert total==5,total
assert states[1]['drag']==dict(visible=True,count=5,target_ring=True)
assert states[4]['chest']['slots'][0]['count']==4 and states[4]['chest']['slots'][1]['count']==1
assert states[-1]['inventory']['slots'][0]['count']==4 and states[-1]['chest']['slots'][0]['count']==0 and states[-1]['chest']['slots'][1]['count']==1
saved=json.loads(a.save.read_bytes());assert saved['version']==SAVE_VERSION and len(saved['chests'])==1
normalize=lambda rows:[s if s['count'] else dict(value=0,count=0) for s in rows]
assert normalize(saved['chests'][0][1]['slots'])==normalize(states[-1]['chest']['slots'])
assert normalize(saved['players']['1']['view']['inventory']['slots'])==normalize(states[-1]['inventory']['slots'])
assert saved['chests'][0][1]['identity']==states[-1]['bench']['identity']
for stage in [0,1,3,4,6]:
 with Image.open(ROOT/'validation'/r.get('images',{}).get(str(stage),f'chest-ui-{stage}.png')) as image:assert image.size==(width,height)
ui=[s for s in r['audio'] if '/UI/' in (s['path'] or '')];assert len(ui)==5
assert sum(s['path'].endswith('/ButtonClick.wav') for s in ui)==3 and sum(s['path'].endswith('/ItemMoved.wav') for s in ui)==2
catalog={x['file']:x for x in json.loads((ROOT/'assets/imported/catalog.json').read_bytes())};paths=sorted({s['path'] for s in ui})
for sound in ui:assert sound['volume']==1 and sound['speed']==1
for path in paths:
 with wave.open(str(ROOT/'assets'/path),'rb') as wav:
  assert wav.getsampwidth()==2 and wav.getcomptype()=='NONE';pcm=wav.readframes(wav.getnframes());raw=b'\0\0'+struct.pack('<iii',wav.getnchannels(),wav.getframerate(),len(pcm))+pcm
 source=catalog[path.removeprefix('imported/')];assert len(raw)==source['bytes'] and hashlib.sha256(raw).hexdigest()==source['sha256']
report=dict(native_images=5,visible_slots=32+states[-1]['inventory']['visible'],source_16_slot_chest_and_inventory_grid_bounds=True,source_virtual_ui_scale=ui_scale,physical_cell_geometry_within_one_rounding_pixel=True,window_events_to_authority_transfer_split_withdraw=True,replica_inventory_not_mutated=True,inventory_and_chest_conserve_five_wood=True,confirmed_saved_slots_and_identity_match=True,actual_ui_sinks=5,original_pcm_and_format_hashes_match=len(paths),volume_and_speed_one=True,physical_input_claimed=False,original_framebuffer_compared=False)
a.output.write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
