"""Independent checks of source virtual UI layout against private GPU capture and saved authority."""
import argparse,json,math,struct
from pathlib import Path
from PIL import Image
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--report',type=Path,required=True);p.add_argument('--save',type=Path,required=True);p.add_argument('--log',type=Path,required=True);a=p.parse_args()
r=json.loads(a.report.read_bytes());saved=json.loads(a.save.read_bytes());log=a.log.read_text(encoding='utf8',errors='replace')
for bad in ['panicked at','Validation Error','ICU4X data error','Localization ui-']:assert bad not in log,bad
assert r['saved'] and r['legacy_fixture_before_runtime'] and r['scripted_normal_inactive_input']
assert not r['post_runtime_inventory_core_pose_injection'] and not r['physical_input_claimed'] and r['native_cursor_grab']=='None'
assert r['terrain_meshes']>=49 and r['center_terrain_mesh_present']
f=lambda x:struct.unpack('<f',struct.pack('<f',x))[0]
w,h=r['physical_size'];target=f(850/f(r['ui_scale']));scale=f(w/target);minimum=f(f(target*9)/16)
available=[target,f(f(target/w)*h)]
if f(h/scale)<minimum:scale=f(h/minimum);available=[f(f(minimum/h)*w),minimum]
square=f(scale*scale);available=[f(f(square*x)/square) for x in available]
assert f(r['source_root_scale'])==scale and list(map(f,r['source_available']))==available,(r,available)
count=max(7,min(10 if r['inventory']['creative'] else 7,int(f(f(f(available[0]-320)-25)/72))))
assert r['visible']==r['inventory']['visible']==count and r['selected']==min(9,count-1)
cells=sorted(r['cells'],key=lambda c:c['index']);assert [c['index'] for c in cells]==list(range(count))
# Bevy rounds source virtual geometry to physical pixels; allow one raster rounding pixel.
size=f(72*scale)
for i,c in enumerate(cells):
 assert all(abs(x-size)<=1.01 for x in c['size']),c
 expected=[w/2+(i-(count-1)/2)*size,h-size/2]
 assert all(abs(x-y)<=1.01 for x,y in zip(c['center'],expected)),(c,expected)
assert all(s['count']==0 for s in r['inventory']['slots'][count:10])
pickables=r['pickables'];expected=[] if count==10 else ([1,1,1] if r['inventory']['creative'] else [5,2,1])[count-7:]
assert [x['count'] for x in pickables]==expected,(pickables,expected)
assert [x['value'] for x in pickables]==[9,3|(1<<14),29][count-7:]
for x in pickables:assert x['position']==[.5,65.5,.5] and list(map(f,x['velocity']))==list(map(f,[-.64421767,0.,-.7648422]))
actor=saved['players'][str(saved['local_owner'])]['view']
assert actor['inventory']==r['inventory'] and actor['selected']==r['selected']
def normalized_pickables(rows):
 return [dict(x,position=list(map(f,x['position'])),velocity=list(map(f,x['velocity']))) for x in rows]
assert normalized_pickables(saved['pickables']['items'])==normalized_pickables(pickables)
with Image.open(ROOT/'validation'/r['image']) as image:
 assert image.size==(w,h) and image.convert('RGB').getextrema()!=((0,0),(0,0),(0,0))
 # Private flat course must actually render its grass, not only queue terrain mesh entities.
 pixels=image.convert('RGB').load();grass=0
 for y in range(h//2,5*h//6):
  for x in range(w//2):
   red,g,blue=pixels[x,y];grass+=g*10>red*12 and g*10>blue*11
 assert grass>=20000 and grass==r['actual_terrain_grass_pixels'],('Terrain render not ready',grass)
out=dict(artifact=r['artifact'],visible_slots=count,physical_size=[w,h],dpi=r['dpi'],source_virtual_layout_exact=True,physical_cell_geometry_within_one_rounding_pixel=True,actual_terrain_grass_pixels=grass,authority_hidden_drop_counts=expected,saved_inventory_and_pickables_match=True,physical_input_claimed=False,original_framebuffer_compared=False)
(ROOT/'validation'/f"{r['artifact']}-check.json").write_text(json.dumps(out,indent=2)+'\n',encoding='utf8');print(json.dumps(out,indent=2))
