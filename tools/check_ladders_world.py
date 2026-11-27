"""Native normal-input climb/down/climb/jump/landing and real AudioSink checks."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import struct
import wave
from PIL import Image

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--save', type=Path, required=True)
args = parser.parse_args()
r = json.loads((root/'validation/ladders-world-report.json').read_bytes())
assert r['production_authority'] and r['initial_course_before_runtime'] and r['save_acknowledged']
assert not any(r[k] for k in ('render_injection', 'sound_injection', 'post_transfer_pose_injection'))
assert r['descended'] > 1.8 and r['max_camera_y'] > 72.25
assert r['top'][1] > 71.49 and r['top'][2] < -.8
assert abs(r['landed'][1]-66.54875183105469) < .02 and r['landed'][2] > 1
a = r['audio']
assert a['pending'] == a['active_sinks'] == 0
assert a['played'] == a['observed_sink_count'] >= 8
assert a['played']+a['dropped'] == a['received']
assert any('/WoodenLadder/' in s['path'] for s in a['recent'])
strong = [s for s in a['recent'] if s['minimum'] == 4 and s['queued_volume'] == 1.5]
assert len(strong) >= 2 and all(s['volume'] == 1 for s in strong)
sinks = {s['id']: s for s in a['observed_sinks']}
for sound in a['recent']:
    speed = struct.unpack('<f', struct.pack('<f', math.pow(2, sound['pitch'])))[0]
    assert sound['speed'] == min(max(speed, .5), 2)
    assert sound['volume'] == min(max(sound['queued_volume'], 0), 1)
    if sound['id'] in sinks:
        assert sinks[sound['id']]['volume'] == sound['volume']
        assert sinks[sound['id']]['speed'] == sound['speed']
    assert 0 <= sound['played']-sound['scheduled'] < .2
paths = {s['path'] for s in a['recent']}
catalog = {s['file']: s for s in json.loads((root/'assets/imported/catalog.json').read_bytes())}
for path in paths:
    with wave.open(str(root/'assets'/path), 'rb') as wav:
        assert wav.getsampwidth() == 2 and wav.getcomptype() == 'NONE'
        pcm = wav.readframes(wav.getnframes())
        raw = b'\0\0'+struct.pack('<iii', wav.getnchannels(), wav.getframerate(), len(pcm))+pcm
    entry = catalog[path.removeprefix('imported/')]
    assert len(raw) == entry['bytes'] and hashlib.sha256(raw).hexdigest() == entry['sha256']
saved = json.loads(args.save.read_bytes())
assert saved['blast']['state']['material_audio']['next'] == a['received']+1
for actor in saved['players'].values():
    assert 'motion' not in actor['body']
    assert actor['body']['profile']['ladder'] == 2.5
image = Image.open(root/'validation/ladders-world.png')
assert image.size == (1180, 720)
checks = dict(all_pass=True, production_authority=True, ordinary_input_route=True,
              native_world_image=True, descended=r['descended'], reached_top=True,
              jumped_and_landed=True, native_audio_sinks=a['observed_sink_count'],
              strong_footfalls=len(strong), source_queued_volume=1.5,
              source_device_volume=1, sink_settings_match=True,
              original_pcm_and_format_hashes_match=len(paths), sounds_retired=True,
              transient_ladder_not_saved=True, save_acknowledged=True,
              original_gpu_pixel_comparison=False, waveform_recorded=False)
(root/'validation/ladders-world-checks.json').write_text(json.dumps(checks, indent=2)+'\n', encoding='utf-8')
print(json.dumps(checks, indent=2))
