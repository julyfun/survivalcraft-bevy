"""Check normal native body-panel feeding against the actual server save and PNGs."""
import argparse
import json
from pathlib import Path
from PIL import Image
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__)
for name in ['report','save','log']:p.add_argument('--'+name,type=Path,required=True)
a=p.parse_args();r=json.loads(a.report.read_bytes());s=json.loads(a.save.read_bytes());log=a.log.read_text(encoding='utf8',errors='replace')
for bad in ['panicked at','Validation Error','ICU4X data error','Localization ui-','Unable to find default audio output device']:assert bad not in log,bad
assert r['saved'] and r['normal_keyboard_state_and_window_events'] and not r['post_runtime_actor_inventory_or_camera_injection']
assert not r['physical_input_claimed'] and r['native_cursor_grab']=='None'
states=r['states'];assert [x['stage'] for x in states]==[0,1,2]
kind=r['kind'];before=states[0];after=states[2];actor=s['players'][str(s['local_owner'])];slot=0 if kind=='creative' else 10
portrait=ROOT/'validation'/f"feeding-portrait-{kind}-{r['locale']}-dpi{r['dpi']:g}.png"
with Image.open(portrait) as image:
 assert image.size==(320,576)
 pixels=list(image.convert('RGBA').get_flattened_data());opaque=sum(p[3]>0 for p in pixels)
 assert 1000<opaque<len(pixels)*3//4 and len(set(pixels))>16,(opaque,len(set(pixels)))
assert states[1]['drag']['visible'] and states[1]['drag']['over']==49 and states[1]['drag']['target_ring']
assert states[1]['drag']['visual_alignment_error']<1,states[1]['drag']
assert all(x['clothes']['layers']==before['clothes']['layers'] for x in states)
assert actor['clothing']['layers']==before['clothes']['layers']
assert actor['view']['inventory']['slots'][slot]['value']==after['source']['value']
assert actor['view']['inventory']['slots'][slot]['count']==after['source']['count'] or kind=='creative'
rejected=kind in ['full','rejection'];assert actor['food_statistics']['eaten']==(0 if rejected else 1)
if rejected:
 assert before['source']==after['source'] and abs(before['food']-after['food'])<.01
 expected={'full':{'en-US':'You are full, no more food!','zh-CN':'你已经吃饱了，不能再吃了！'},'rejection':{'en-US':'You feel too sick to eat this','zh-CN':'你病得太重，吃不下这个'}}
 assert after['notice']==expected[kind][r['locale']]
elif kind in ['milk','soup','creative']:
 assert after['source']==dict(value=90,count=9999 if kind=='creative' else 1)
else:
 assert after['source']==dict(value=before['source']['value'],count=before['source']['count']-1)
if not rejected:
 sounds=[x for x in after['audio']['recent'] if '/HumanEat/' in x['path']]
 assert len(sounds)==1 and any(x['id']==sounds[0]['id'] for x in after['audio']['observed_sinks'])
 if kind=='creative':assert abs(after['food']-.9)<.00001
 else:assert abs(after['food']-min(before['food']+{'milk':.15,'soup':.25,'cooked':.8,'sick':.8}[kind],1))<.01
if kind=='sick':
 assert after['sickness']['puking'] and after['sickness']['greenout']>.2 and after['camera_pitch']<0
 assert actor['food_statistics']['sick']==actor['food_statistics']['puked']==1
 assert set(actor['sickness'])=={'duration'} and actor['sickness']['duration']>890
 for voice in ['MaleMoan','MalePuke']:
  sounds=[x for x in after['audio']['recent'] if '/'+voice+'/' in x['path']]
  assert sounds and any(v['id']==x['id'] for x in sounds for v in after['audio']['observed_sinks']),voice
for name in r['images'].values():
 with Image.open(ROOT/'validation'/name) as image:
  assert list(image.size)==r['physical_size'];w,h=image.size;pixels=image.convert('RGB').load()
  grass=sum(g*10>red*12 and g*10>blue*11 for y in range(h//2,5*h//6) for x in range(w//6) for red,g,blue in [pixels[x,y]])
  assert grass>=5000,(name,grass)
report=dict(kind=kind,locale=r['locale'],dpi=r['dpi'],native_images=3,portrait_image=portrait.name,portrait_opaque_pixels=opaque,portrait_has_transparent_background=True,ordinary_body_panel_drag=True,actual_target_ring=True,authoritative_food_inventory_and_statistics_saved=True,source_bucket_return=kind in ['milk','soup','creative'],typed_localized_rejection=rejected,actual_HumanEat_AudioSink=not rejected,sickness_greenout_and_forced_camera=kind=='sick',physical_input_claimed=False,original_framebuffer_parity_claimed=False,particle_geometry_claimed=False)
out=ROOT/'validation'/f"feeding-ui-{kind}-{r['locale']}-dpi{r['dpi']:g}-check.json";out.write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
