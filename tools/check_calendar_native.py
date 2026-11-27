"""Check original calendar metadata, actual gauge polling and native seasonal scenes."""
import json
import struct
from pathlib import Path

import numpy as np
from PIL import Image

root = Path(__file__).resolve().parent.parent
reference = json.loads((root / 'tests/fixtures/calendar24/reference.json').read_bytes())
checks = {}
cases = {}
images = {}
f32 = lambda value: struct.pack('<f', value)
for season, mode, year in [(0, 1, .125), (1, 1, .375), (2, 1, .625), (3, 1, .875), (2, 2, .625)]:
    label = f'{season}-{mode}'
    data = json.loads((root / f'validation/calendar-native-{label}.json').read_bytes())
    image = np.array(Image.open(root / f'validation/calendar-native-{label}.png').convert('RGBA'))
    cases[label] = data
    images[label] = image
    actual = data['environment']
    expected = next(s['state'] for s in reference['lookups']
                    if s['elapsed'] == 300 and s['state']['year'] == year
                    and s['state']['mode'] == mode and s['state']['time_enabled']
                    and s['state']['offset'] == 0)
    checks[f'{label}_authority_and_replica'] = all(data[k] for k in
        ['native_gpu_capture', 'production_authority', 'replica_environment_matches'])
    checks[f'{label}_original_season_and_name'] = all(actual[k] == expected[k] for k in
        ['season', 'name', 'season_temperature', 'season_humidity'])
    checks[f'{label}_original_day_boundaries_and_sky'] = (
        all(f32(a) == f32(b) for a, b in zip(actual['starts'], expected['starts']))
        and all(f32(actual[k]) == f32(expected[k]) for k in ['time_of_day', 'sky']))
    checks[f'{label}_actual_gauge_poll_matches_environment'] = (
        data['elapsed'] > 304.25 and data['thermometers'] ==
        [dict(cell=[3, 65, 0], reading=data['expected_gauge'])])
    checks[f'{label}_opaque_native_world_and_hud'] = bool(
        image.shape == (720, 1180, 4) and (image[..., 3] == 255).all()
        and image[630:650, 380:740, :3].max() >= 230)

summer, autumn, winter, spring, night = [cases[k] for k in ['0-1','1-1','2-1','3-1','2-2']]
checks['gauge_cools_summer_autumn_winter'] = (
    summer['expected_gauge'] > autumn['expected_gauge'] > winter['expected_gauge'])
checks['gauge_cools_further_at_night'] = night['expected_gauge'] < winter['expected_gauge']
checks['body_target_responds_to_season_and_night'] = (
    summer['body_vitals']['target'] > autumn['body_vitals']['target'] > winter['body_vitals']['target']
    > night['body_vitals']['target'])
checks['equal_original_autumn_spring_climate_gives_equal_vertex_tints'] = autumn['tints'] == spring['tints']
checks['winter_changes_grass_leaf_and_water_tints'] = all(
    a['linear'] != b['linear'] for a, b in zip(summer['tints'], winter['tints']))

# Fixed floor region excludes water, gauge, trees, hand and HUD. This checks
# that actual rendered world pixels change, beyond metadata and CPU tints.
floor = {k: im[450:520, 400:600, :3].astype(float).mean((0, 1)) for k, im in images.items()}
checks['winter_pixels_shift_from_green_towards_blue'] = bool(
    floor['0-1'][1] - floor['0-1'][2] > floor['2-1'][1] - floor['2-1'][2] + 30)
checks['actual_night_floor_is_darker'] = bool(floor['2-2'].mean() < floor['2-1'].mean() * .2)
report = dict(checks=checks, floor_mean_rgb={k: v.tolist() for k,v in floor.items()},
              scope='Production authority snapshots, original clock/curves, actual four-second gauge polling and Bevy Vulkan scenes. No original full-device GPU parity or deciduous phenology claim.')
(root / 'validation/calendar-native-checks.json').write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
print(json.dumps(report, indent=2))
assert all(checks.values()), [k for k,v in checks.items() if not v]
