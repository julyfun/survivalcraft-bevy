"""Check the ordinary authority-driven capture and native thunder playback."""
import argparse
import json
from pathlib import Path
import math
import numpy as np
from PIL import Image

root = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--save', type=Path, default=root/'target/lightning-world-qa/survival-lightning-course-42.server.json')
args = p.parse_args()
report = json.loads((root/'validation/lightning-world-report.json').read_text(encoding='utf-8'))
assert report['native_gpu_capture'] and report['production_authority']
assert not report['render_override'] and not report['position_injection_after_transfer']
s = report['submission']
v = s['lightning']
assert v['id'] == 1 and v['position'] == [2, 65, 0] and .2 < v['brightness'] < .6
assert s['received_events'] == 1 and s['vertices'] > 1000
assert s['sky']['input']['flash'] == v['brightness']
assert report['capture_callback']['game_time'] >= s['game_time']
audio = report['final_audio']
assert audio['native_audio_sink_observed'] and audio['sounds_spawned'] == 1
sound = audio['last_sound']
assert sound['path'].startswith('imported/Audio/ThunderNear/ThunderNear') and sound['path'].endswith('.wav')
assert sound['volume'] == 1 and sound['pitch'] == v['pitch']
fragments = report['final_fragments']
assert fragments['received'] == 1 and fragments['created_particles'] == 125
assert fragments['systems'] == fragments['active_particles'] == 0
distance = math.hypot(s['camera'][0]-2, s['camera'][2])
assert abs(sound['scheduled']-(v['started']+min(distance/120, 3))) < 1e-5
assert 0 <= sound['played']-sound['scheduled'] <= 1/30+.01
rgb = np.asarray(Image.open(root/'validation/lightning-world.png').convert('RGB'))
assert rgb.shape == (720, 1180, 3)
roi = rgb[240:590, 400:800].astype(float).mean(axis=2)
background = float(np.median(roi))
assert 50 < background < 220  # Actual partial flash, not a saturated white frame.
bright = roi > background+4
bright[110:130, 180:200] = False  # Exclude the reticle from visible-bolt evidence.
ys, xs = np.nonzero(bright)
assert len(xs) > 200 and int(ys.max()-ys.min()) > 160
saved = json.loads(args.save.read_text(encoding='utf-8'))
assert saved['players']['1']['view']['lightning_strikes'] == 1
assert saved['players']['1']['view']['health'] < 1
output = dict(all_pass=True, production_authority=True, render_injection=False,
              checks=['server flash drives actual sky input', 'production-generated bolt visible',
                      'partial sky flash captured', 'near thunder actual imported WAV',
                      'original distance delay and pitch', 'native AudioSink created',
                      'authoritative strike statistic and body damage saved',
                      '125 source fragments created and fully retired'],
              visible_bolt_pixels=int(len(xs)), background=background,
              sounds_spawned=audio['sounds_spawned'], native_audio_sink=True,
              source_fragments_created=125, final_active_fragments=0)
(root/'validation/lightning-world-checks.json').write_text(json.dumps(output, indent=2)+'\n', encoding='utf-8')
print(json.dumps(output, indent=2))
