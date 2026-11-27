"""Check native water/drying capture states and original opaque temperature pixels."""
import json
from pathlib import Path
from PIL import Image

root=Path(__file__).resolve().parents[1]
report=json.loads((root/'validation/vitals-native-report.json').read_bytes())
atlas=Image.open(root/'assets/imported/Atlases/AtlasTexture.png').convert('RGBA')
checks={}
for name in ['water','drying']:
    data=report[name]
    image=Image.open(root/f'validation/vitals-native-{name}.png').convert('RGBA')
    assert list(image.size)==data['window_pixels']==[1180,720]
    cx,cy=data['bar_center'];w,h=data['bar_size']
    assert [w,h]==[50,14]
    actual=image.crop((int(cx-w/2),int(cy-h/2),int(cx+w/2),int(cy+h/2)))
    expected=atlas.crop(tuple(int(v) for p in data['atlas_rect'] for v in p))
    errors=[]
    for pixel,original in zip(actual.get_flattened_data(),expected.get_flattened_data()):
        if original[3]==255:errors.extend(abs(pixel[i]-original[i]) for i in range(3))
    assert errors and max(errors)==0,(name,max(errors))
    checks[name]=dict(opaque_source_pixels=len(errors)//3,maximum_rgb_difference=0,bar=data['vitals']['bar'])
assert report['water']['vitals']['wetness']>.8
assert report['drying']['vitals']['wetness']<report['water']['vitals']['wetness']-.005
assert report['drying']['vitals']['target']>report['water']['vitals']['target']
assert checks['water']['bar']==2 and checks['drying']['bar']==4
checks['scope']='Opaque thermometer pixels compared to original atlas; not a whole-game GPU parity claim.'
(root/'validation/vitals-native-pixels.json').write_text(json.dumps(checks,indent=2)+'\n',encoding='utf-8')
print(json.dumps(checks,indent=2))
