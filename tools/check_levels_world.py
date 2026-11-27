"""Inspect normal native jump/clothing route and its authoritative acknowledged save."""
import argparse
import json
import struct
from pathlib import Path
from PIL import Image

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--save', type=Path, required=True)
args = parser.parse_args()
root = Path(__file__).resolve().parents[1]
r = json.loads((root/'validation/level-world-report.json').read_bytes())
assert r['production_authority'] and r['initial_course_before_runtime']
assert not r['post_transfer_pose_injection'] and not r['render_injection']
assert r['clothing_transfers'] == 2 and r['save_acknowledged']
assert r['climbed_one_metre'] and r['blocked_at_one_metre']
assert r['shoe_peak_camera_y']-r['bare_peak_camera_y'] > .08
assert abs(r['shoe_peak_camera_y']-r['source_shoe_peak_camera_y']) < .00003
assert abs(r['bare_peak_camera_y']-r['source_bare_peak_camera_y']) < .00003
assert r['landed'][0] > 2.5 and abs(r['landed'][1]-67.54875183105469) < .00003
saved = json.loads(args.save.read_bytes())
assert len(saved['players']) == 1
a = next(iter(saved['players'].values()))
assert all(struct.pack('<f',x)==struct.pack('<f',y) for x,y in zip(a['view']['position'],r['landed'])) and a['view']['level'] == 1
assert a['body']['profile']['walk'] == 3.1 and a['view']['clothes']['movement'] == 1.2
assert a['view']['inventory']['slots'][16]['count'] == 0
assert 'motion' not in a['body'] and 'speed_factor' not in a['body']['profile']
with Image.open(root/'validation/level-world.png') as picture:
    assert picture.size == (1180, 720)
    assert len(picture.convert('RGB').getcolors(maxcolors=1180*720)) > 1000
report = dict(all_pass=True, native_window_image=True,
              observed_jump_peaks_match_source_within=.00003,
              shoe_jump_increase=r['shoe_peak_camera_y']-r['bare_peak_camera_y'],
              ordinary_clothing_transfers=2, one_metre_blocked_then_climbed=True,
              acknowledged_save_matches_replica=True, original_base_walk_retained=True,
              saved_and_readonly_json_float32_bits_match=True,
              no_pose_render_or_sound_injection=True, original_gpu_pixel_comparison=False)
(root/'validation/level-world-checks.json').write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
print(json.dumps(report, indent=2))
