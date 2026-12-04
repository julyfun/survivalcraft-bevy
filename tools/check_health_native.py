"""Validate the actual native death/respawn route and its captured framebuffer."""
import argparse
import json
from pathlib import Path
from PIL import Image
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--save',type=Path,required=True);a=p.parse_args()
r=json.loads(Path('validation/health-native-report.json').read_text())
s=json.loads(a.save.read_text());actor=s['players']['1']
assert r['death']['life']['cause']=='Impact with the ground'
assert 0 < r['death']['life']['red'] <= 4 and 0 <= r['death']['life']['flash'] <= 10
corpse=r['corpse']
assert corpse['visible_meshes'] >= 6 and abs(corpse['up'][1]) < 0.05
assert r['respawn']['health']==r['respawn']['air']==1
assert all(x['count']==0 for x in r['respawn']['inventory']['slots'])
assert all(not layer for layer in r['respawn']['clothes']['layers'])
assert actor['view']['health']==1 and actor['view']['level']==5
assert all(x['count']==0 for x in actor['view']['inventory']['slots'])
assert all(not layer for layer in actor['view']['clothes']['layers'])
with Image.open(r['image']) as picture:
    picture=picture.convert('RGB');assert picture.size==(1180,720)
    assert len(picture.getcolors(maxcolors=1180*720))>1000
    # The former temperature widget occupies this otherwise bare ground patch.
    dark=sum(max(pixel)<35 for pixel in picture.crop((590,608,645,625)).get_flattened_data())
    assert dark<10,('Dead controls still visible',dark)
    white=sum(min(pixel)>235 for pixel in picture.crop((190,95,1020,296)).get_flattened_data())
    assert white>1000,('Death message missing from actual image',white)
    skin=sum(r-g>20 and g-b>11 for r,g,b in picture.crop((525,339,658,393)).get_flattened_data())
    assert skin>350,('The local corpse texture is missing from the framebuffer', skin)
report=dict(native_normal_input_route=True,authoritative_fall_and_death=True,
    death_message_and_camera_captured=True,dead_temperature_control_hidden=True,
    actual_framebuffer_size=[1180,720],native_respawn_and_acknowledged_save=True,
    respawn_health_and_air_full=True,respawn_level=5,respawn_inventory_and_clothing_empty=True,
    original_gpu_framebuffer_compared=False,own_corpse_visible_meshes=corpse['visible_meshes'],
    corpse_framebuffer_skin_pixels=skin)
Path('validation/health-native-checks.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8')
print(json.dumps(report,indent=2))
