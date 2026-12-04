"""Check four real hidden-GPU death captures, localized state, cursor safety and acknowledged saves."""
from protocol_version import SAVE_VERSION
import argparse,hashlib,json
from pathlib import Path
from PIL import Image
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--save-root',type=Path,required=True);a=p.parse_args();rows=[]
for mode in ['Cruel','Adventure']:
 for locale in ['en-US','zh-CN']:
  name=f'modes-ui-{mode}-{locale}';r=json.loads((ROOT/f'validation/{name}.json').read_bytes());directory=a.save_root/f'{mode}-{locale}';log=(directory/'native.log').read_text(encoding='utf8',errors='replace')
  for forbidden in ['panicked at','ICU4X data error','Validation Error','Localization ui-','No segmentation model']:assert forbidden not in log,forbidden
  assert r['mode']==mode and r['locale']==locale and r['rules']['mode']==mode and r['server_health']==0 and r['life']['respawn_ready'] and r['life']['cause']=='Impact with the ground'
  assert r['scripted_normal_input_and_GPU'] and not r['physical_input_claimed'] and not r['post_runtime_core_inventory_or_pose_injection'] and r['saved'] and r['native_cursor_grab']=='None'
  if locale=='zh-CN':assert r['font']=='fonts/NotoSansSC/NotoSansSC.ttf' and '你已死亡' in r['text'] and ('残酷模式无法重生' if mode=='Cruel' else '点击重新开始冒险') in r['text']
  else:assert 'YOU HAVE DIED' in r['text'] and ('Cannot respawn in "Cruel" game mode' if mode=='Cruel' else 'Tap to restart adventure') in r['text']
  saved=json.loads((directory/f'{mode.lower()}-health-course-42.server.json').read_bytes());assert saved['version']==SAVE_VERSION and saved['world_rules']==r['rules'] and saved['players'][str(saved['local_owner'])]['view']['health']==(1 if mode=='Adventure' else 0)
  if mode=='Adventure':
   assert not r['rules']['adventure_respawn'] and r['restored']['world_resets']==1 and r['restored']['health']==1 and r['restored']['elapsed']==0 and r['restored']['terrain_meshes']>=20
   with Image.open(ROOT/'validation'/r['restored']['image']) as image:assert image.size==(1180,720)
  path=ROOT/'validation'/r['image']
  with Image.open(path) as image:
   assert image.size==(1180,720);data=image.convert('RGB').crop((40,200,1140,550)).tobytes();pixels=sum(data[i]>210 and data[i+1]>210 and data[i+2]>210 for i in range(0,len(data),3));assert pixels>500,pixels
  rows.append(dict(mode=mode,locale=locale,visible_message_light_pixels=pixels,sha256=hashlib.sha256(path.read_bytes()).hexdigest(),acknowledged_format_4_save=True,readonly_session_and_normal_input=True))
report=dict(cases=rows,native_images=6,adventure_world_reset_received_and_terrain_rebuilt=True,physical_input_claimed=False,original_framebuffer_compared=False,complete_visual_project_reset_claimed=False,native_cursor_grab='None')
(ROOT/'validation/modes-native-check-report.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
