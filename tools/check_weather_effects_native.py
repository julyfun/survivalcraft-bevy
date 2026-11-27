"""Validate real impact pools and audio sinks on ordinary open-to-roof input routes."""
import json
from pathlib import Path

import numpy as np
from PIL import Image

root = Path(__file__).resolve().parent.parent
checks = {}
for season, name, index in [(0,'rain',0),(2,'snow',1)]:
    initial = json.loads((root/f'validation/weather-effects-native-{season}.json').read_bytes())
    roof = json.loads((root/f'validation/weather-effects-native-{season}-roof.json').read_bytes())
    for label, data in [('open',initial),('roof',roof)]:
        checks[f'{name}_{label}_production_capture'] = data['native_gpu_capture'] and data['production_authority']
        checks[f'{name}_{label}_actual_audio_sink_ready'] = len(data['audio_sinks']) == 1
        materials = data['world_materials']
        shafts = materials['shaft_materials']
        particles = [m for m in materials['particle_materials'] if m['texture'] and ('SplashParticle' in m['texture'] or 'FireParticle' in m['texture'])]
        checks[f'{name}_{label}_actual_shafts_use_shared_fog'] = len(shafts) == 2 and all(m['fog_enabled'] and m['haze'][3] == 1 and m['layer'][3] == 0 for m in shafts)
        checks[f'{name}_{label}_actual_impacts_and_fire_use_shared_fog'] = len(particles) >= 3 and all(m['fog_enabled'] and m['haze'][3] == 1 and m['layer'][3] == 0 and m['alpha_threshold'] == 0 for m in particles)
        checks[f'{name}_{label}_sink_volume_matches_source_envelope'] = abs(data['audio_sinks'][0]['volume']-data['presentation']['rain_sound']['volume']) < .0001
        path = root/f"validation/weather-effects-native-{season}{'-roof' if label=='roof' else ''}.png"
        image = np.asarray(Image.open(path).convert('RGBA'))
        checks[f'{name}_{label}_opaque_world_and_hud'] = bool(image.shape==(720,1180,4) and (image[...,3]==255).all() and image[630:650,380:740,:3].max()>=230)
    impacts = initial['impacts']
    checks[f'{name}_impact_quads_and_particles_present'] = impacts['vertices'][index]>0 and impacts['active_particles'][index]>0 and impacts['impact_totals'][index]>100
    checks[f'{name}_other_impact_type_absent'] = impacts['vertices'][1-index]==0 and impacts['active_particles'][1-index]==0
    checks[f'{name}_ordinary_input_walk_reaches_roof'] = roof['ordinary_input_roof_route'] and initial['camera'][0]<1 and roof['camera'][0]>13.3 and abs(roof['camera'][2]-initial['camera'][2])<.01
    checks[f'{name}_roof_column_is_above_camera'] = roof['camera_shaft']['y_limit']==70 and roof['camera'][1]<70
    if name == 'rain':
        checks['open_rain_audio_is_playing'] = not initial['audio_sinks'][0]['paused'] and initial['audio_sinks'][0]['volume']>.9
        checks['roof_attenuates_actual_audio_sink'] = not roof['audio_sinks'][0]['paused'] and 0<roof['audio_sinks'][0]['volume']<initial['audio_sinks'][0]['volume']*.5
        checks['roof_stops_wetting'] = roof['vitals']['wetness']<initial['vitals']['wetness']+.3
    else:
        checks['snow_is_silent_rain_loop'] = all(d['audio_sinks'][0]['paused'] and d['audio_sinks'][0]['volume']==0 for d in [initial,roof])
        checks['snow_still_does_not_wet'] = initial['vitals']['wetness']==roof['vitals']['wetness']==0
report = dict(checks=checks, scope='Production shaft impact callbacks, real original-texture meshes, actual Bevy audio sinks and ordinary movement under a large roof. Does not claim physical speaker/loopback capture or original device pixels.')
(root/'validation/weather-effects-native-checks.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8')
print(json.dumps(report,indent=2))
assert all(checks.values()), [k for k,v in checks.items() if not v]
