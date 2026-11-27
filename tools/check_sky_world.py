"""Verify ordinary authority-driven sky captures, with no geometry override."""
import json
import math
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
checks = {}
for name, year, mode in [('0-1', .125, 1), ('0-3', .125, 3), ('2-1', .625, 1), ('2-2', .625, 2)]:
    data = json.loads((ROOT / f'validation/sky-world-native-{name}.json').read_text())
    sky, env = data['sky'], data['environment']
    image = np.asarray(Image.open(ROOT / f'validation/sky-world-native-{name}.png').convert('RGBA'))
    prefix = name + '_'
    checks[prefix+'production_authority_without_geometry_injection'] = data['production_authority'] and data['native_gpu_capture'] and not data['source_geometry_injection']
    checks[prefix+'requested_calendar_from_authority'] = env['year'] == year and env['mode'] == mode
    checks[prefix+'actual_sky_uses_authority_calendar'] = sky['input']['year'] == env['year'] and sky['input']['time'] == env['time_of_day'] and sky['moon'] == env['moon']
    checks[prefix+'cloud_drift_uses_server_session_clock'] = abs(sky['game_time']-data['game_time']) <= 1/30 + 1e-8 and data['game_time'] > 3 and data['elapsed'] > 300
    checks[prefix+'original_dome_and_cloud_grid'] = sky['dome_vertices'] == 128 and any(b['texture'] == 'Clouds' and b['vertices'] == 49 and b['indices'] == 216 for b in sky['batches'])
    checks[prefix+'sky_batches_keep_depth_read_only'] = all(not b['depth_write'] for b in sky['batches'])
    target = f"Moon{env['moon']+1}" if mode == 2 else 'Sun'
    checks[prefix+'correct_celestial_texture'] = any(b['texture'] == target and b['vertices'] == 4 for b in sky['batches'])
    bounds = sky['input']['starts']
    mid = (bounds[1] + ((bounds[2]-bounds[1]) % 1)*.5) % 1
    angle = math.pi*2*(sky['input']['time']-mid)
    season = -.4-.7*(.5-.5*math.cos((year-.125)*2*math.pi))
    direction = np.array([math.sin(angle), math.cos(angle)*math.cos(season), math.cos(angle)*math.sin(season)])
    if mode == 2:
        direction *= -1
    checks[prefix+'ordinary_look_faces_original_seasonal_orbit'] = float(np.dot(direction, data['direction'])) > .99999
    checks[prefix+'no_position_teleport'] = bool(np.allclose(data['eye'], [3.5, 66.54875, 6.5], atol=.00001, rtol=0))
    checks[prefix+'opaque_native_world'] = image.shape == (720, 1180, 4) and bool((image[..., 3] == 255).all())
    checks[prefix+'visible_sun_or_moon'] = bool(image[320:390, 550:630, :3].max() > (100 if mode == 2 else 200))
    checks[prefix+'visible_hud'] = bool(image[615:700, 350:800, :3].std() > 20)
result = {'checks': checks, 'scope': 'Production local ServerApp snapshots, ordinary look input and generated production sky geometry. Source-geometry override is absent. Whole scenes are not claimed identical to original device pixels.'}
(ROOT / 'validation/sky-world-checks.json').write_text(json.dumps(result, indent=2)+'\n')
print(json.dumps(result, indent=2))
assert all(checks.values())
