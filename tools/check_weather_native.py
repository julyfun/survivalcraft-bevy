"""Check real rain/snow images plus authoritative exposure and campfire behavior."""
import json
from pathlib import Path

import numpy as np
from PIL import Image

root = Path(__file__).resolve().parent.parent
checks, cases, pixels = {}, {}, {}
for season, kind in [(0, 'rain'), (2, 'snow')]:
    data = json.loads((root/f'validation/weather-native-{season}.json').read_bytes())
    image = np.array(Image.open(root/f'validation/weather-native-{season}.png').convert('RGBA'))
    cases[kind] = data
    checks[f'{kind}_production_authority_and_native_capture'] = data['production_authority'] and data['native_gpu_capture']
    checks[f'{kind}_full_precipitation'] = data['weather']['precipitation'] == 1
    checks[f'{kind}_expected_particle_mesh_present'] = (
        data['presentation'][kind+'_vertices'] > 100 and
        data['presentation'][('snow' if kind == 'rain' else 'rain')+'_vertices'] == 0)
    checks[f'{kind}_original_circle_of_shafts'] = data['presentation']['shafts'] == 197
    checks[f'{kind}_exposed_fire_decays_and_roof_fire_survives'] = (
        data['open_campfire'] & 1023 == data['roof_campfire'] & 1023 == 209 and
        data['open_campfire'] >> 14 == 14 and data['roof_campfire'] >> 14 == 15)
    checks[f'{kind}_roof_raises_precipitation_limit'] = (
        data['open_shaft'] == dict(kind=season//2, intensity=1., y_limit=65) and
        data['roof_shaft'] == dict(kind=season//2, intensity=1., y_limit=70))
    checks[f'{kind}_opaque_world_and_hud'] = bool(
        image.shape == (720,1180,4) and (image[...,3] == 255).all() and
        image[630:650,380:740,:3].max() >= 230)
    sky = image[20:280,10:1000,:3].astype(float)
    white = (sky.min(2) > 235).sum()
    # Cloud texture varies gradually; narrow rain streaks form strong dark
    # horizontal edges against it. These are native pixels, not CPU metadata.
    contrast = (sky[:, :-10].mean(2)+sky[:, 10:].mean(2))*.5-sky[:,5:-5].mean(2)
    pixels[kind] = dict(bright_white_pixels=int(white),dark_streak_pixels=int((contrast>20).sum()))

checks['rain_wets_exposed_player'] = cases['rain']['vitals']['wetness'] > .3
checks['snow_does_not_wet_exposed_player'] = cases['snow']['vitals']['wetness'] == 0
checks['winter_changes_body_temperature_target'] = cases['snow']['vitals']['target'] < cases['rain']['vitals']['target']
checks['rain_streaks_present_in_real_sky_pixels'] = pixels['rain']['dark_streak_pixels'] > 50
checks['snowflakes_present_in_real_sky_pixels'] = pixels['snow']['bright_white_pixels'] > pixels['rain']['bright_white_pixels']+20
report = dict(checks=checks, pixel_metrics=pixels,
              scope='Actual production snapshots, original particle simulation/geometry and native Bevy screenshots. No original full-device GPU parity, thunder, ground snow/ice, secondary splash rendering or rain audio claim.')
(root/'validation/weather-native-checks.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8')
print(json.dumps(report,indent=2))
assert all(checks.values()), [k for k,v in checks.items() if not v]
