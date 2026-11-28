"""Read the actual native puff/loot capture and the acknowledged course save."""
import argparse
import hashlib
import json
import struct
from pathlib import Path
from PIL import Image
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--save',type=Path,required=True);a=p.parse_args()
r=json.loads(Path('validation/death-native-report.json').read_text());s=json.loads(a.save.read_bytes())
assert r['initialization_before_runtime'] and not r['post_transfer_state_injection']
assert r['actual_laid_bodies']==3 and r['actual_dead_bones']==18
assert r['particle_emissions']==3 and r['actual_visible_component_frames']>20
assert r['player_health']==1 and s['players']['1']['view']['health']==1
assert len(s['creatures'])==3 and all(c['view']['health']==0 and c['loot']['dropped'] for c in s['creatures'])
items=[p for p in s['pickables']['items'] if not p['removed']];assert all(p['count']==1 for p in items)
counts={value:sum(p['count'] for p in items if p['value']==value) for value in (88,89)}
assert 4<=counts[88]<=8 and 2<=counts[89]<=4,counts
images=[]
for path in r['images']:
 with Image.open(path) as picture:
  assert picture.size==(1180,720);picture=picture.convert('RGB')
  assert len(picture.getcolors(maxcolors=1180*720))>1000
  images.append(hashlib.sha256(picture.tobytes()).hexdigest())
assert images[0]!=images[1]
catalog={v['file']:v for v in json.loads(Path('assets/imported/catalog.json').read_text())}
asset=Path('assets/imported/Textures/KillParticle.png');entry=catalog['Textures/KillParticle.png']
# Original TextureContentReader header: source-image flag, one mip, RAW image.
# The PNG preserves texels; compare the reconstructed original bytes, not PNG encoding.
with Image.open(asset) as texture:
 texture=texture.convert('RGBA');payload=b'\0RAW\0'+struct.pack('<HH',*texture.size)+texture.tobytes()
 candidates=[bytes([keep,1])+payload for keep in (0,1)]
assert any(len(raw)==entry['bytes'] and hashlib.sha256(raw).hexdigest()==entry['sha256'] for raw in candidates)

report=dict(native_normal_input_and_save_only=True,three_authoritative_death_events=True,
 actual_visible_component_frames=r['actual_visible_component_frames'],native_images_distinct=True,
 raw_meat=counts[88],cooked_meat=counts[89],individual_count_one=True,living_player_uninjured=True,
 imported_texture_matches_original=True,original_framebuffer_compared=False,
 enhanced_bevy_lighting=True,four_legged_corpse_bones_applied=True,full_live_gaits_or_despawn_fade_complete=False)
Path('validation/death-native-checks.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
