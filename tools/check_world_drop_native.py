"""Verify ordinary UI world throws against the production save and actual GPU images."""
import argparse,json,math
from pathlib import Path
from PIL import Image
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--report',type=Path,required=True);p.add_argument('--save',type=Path,required=True);p.add_argument('--log',type=Path,required=True);a=p.parse_args()
r=json.loads(a.report.read_bytes());s=json.loads(a.save.read_bytes());log=a.log.read_text(encoding='utf8',errors='replace')
for bad in ['panicked at','Validation Error','ICU4X data error','Localization ui-']:assert bad not in log,bad
assert r['saved'] and r['normal_keyboard_state_and_window_events'] and not r['post_runtime_core_inventory_pose_injection'] and not r['physical_input_claimed'] and r['native_cursor_grab']=='None'
states=r['states'];assert [x['stage'] for x in states]==[0,1,2]
kind=r['kind'];before=states[0]['source'];after=states[2]['source'];count=20 if kind in ['personal','table'] else 7 if kind=='furnace' else 1 if kind in ['creative','clothing'] else 3 if kind=='bag' else 5
assert states[1]['drag']['visible'] and states[1]['drag']['over'] is None and not states[1]['drag']['target_ring']
assert after['count']==(1 if kind=='clothing' else 0)
if kind=='clothing':assert before['value']!=after['value'] and states[2]['clothes']['layers'][1]==[203|(37<<14)]
items=[x for x in s['pickables']['items'] if not x['removed']];assert len(items)==(2 if kind=='bag' else 1)
matches=[x for x in items if x['value']==before['value'] and x['count']==count];assert len(matches)==1;item=matches[0]
seen=[x for x in states[2]['pickables'] if x['id']==item['id']];assert len(seen)==1 and seen[0]['value']==item['value'] and seen[0]['count']==count
assert item['id'] in states[2]['visible_pickable_meshes'],'Dropped model hidden in inventory view'
assert any(x['id']==item['id'] and x['distance']>1.5 for x in states[2]['pickable_model_distances']),'Model still intersects the camera near plane'
assert r['modal_q_while_inventory_open']==(kind=='bag')
if kind=='bag':
 assert states[0]['inventory']['slots'][0]['count']==0 and any(x['value']==9 and x['count']==5 for x in states[0]['pickables'])
 assert sum(x['count'] for x in items)==8
actor=s['players'][str(s['local_owner'])]['view'];eye=actor['position'];yaw,pitch=actor['yaw'],actor['pitch'];w,h=r['physical_size']
degrees=80.;aspect=w/h;vertical=min(degrees*aspect,degrees);horizontal=vertical*aspect
if horizontal<90:vertical*=90/horizontal
elif horizontal>175:vertical*=175/horizontal
dx=.8*aspect*math.tan(math.radians(vertical)/2);dy=.6*math.tan(math.radians(vertical)/2)
forward=[-math.sin(yaw)*math.cos(pitch),math.sin(pitch),-math.cos(yaw)*math.cos(pitch)];right=[math.cos(yaw),0,-math.sin(yaw)];up=[math.sin(yaw)*math.sin(pitch),math.cos(pitch),math.cos(yaw)*math.sin(pitch)]
direction=[forward[i]+right[i]*dx+up[i]*dy for i in range(3)];n=math.sqrt(sum(x*x for x in direction));direction=[x/n for x in direction]
v=item['velocity'];horizontal_speed=math.hypot(v[0],v[2]);assert horizontal_speed>0
assert abs(v[0]*direction[2]-v[2]*direction[0])/horizontal_speed<.0001,(v,direction)
assert math.dist(item['position'],eye)>.5
if kind=='bag':assert actor['inventory']['slots'][0]['count']==actor['inventory']['slots'][10]['count']==0
elif kind=='creative':assert actor['inventory']['slots'][0]['count']==0
elif kind=='personal':assert actor['personal_crafting']['slots'][0]['count']==0 and actor['personal_crafting']['slots'][4]['count']==0
elif kind=='clothing':assert actor['clothes']['layers'][1]==states[2]['clothes']['layers'][1]
elif kind=='table':assert s['tables'][0][1]['slots'][0]['count']==0 and s['tables'][0][1]['slots'][9]['count']==0
elif kind=='furnace':assert s['furnaces'][0][1]['slots'][3]['count']==0
else:assert s['chests'][0][1]['slots'][0]['count']==0
for stage in range(3):
 with Image.open(ROOT/'validation'/r['images'][str(stage)]) as image:
  assert image.size==(w,h);pixels=image.convert('RGB').load();grass=0
  for y in range(h//2,5*h//6):
   for x in range(w//6):
    red,g,blue=pixels[x,y];grass+=g*10>red*12 and g*10>blue*11
  assert grass>=5000,('World rendering not ready',stage,grass)
report=dict(kind=kind,dpi=r['dpi'],native_images=3,ordinary_UI_drag_to_world=True,source_drop_count=count,modal_Q_while_inventory_open=kind=='bag',clothing_outer_layer_or_crafting_batch_respected=True,saved_pickable_identities=len(items),independent_screen_ray_horizontal_direction_match=True,actual_world_rendered=True,dropped_model_render_visibility_components_accept=True,render_visibility_is_not_pixel_proof=True,native_cursor_grab='None',physical_input_claimed=False,original_framebuffer_compared=False)
out=ROOT/'validation'/f"world-drop-ui-{kind}-dpi{r['dpi']:g}-check.json";out.write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
