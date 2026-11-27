"""Native ordinary walking, source asset payloads and actual AudioSink settings."""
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
report = json.loads((root/'validation/footsteps-world-report.json').read_bytes())
assert report['production_authority'] and report['save_acknowledged']
assert not any(report[k] for k in ('sound_injection', 'render_injection', 'post_transfer_pose_injection'))
assert report['position'][2] < -26
final = report['final']
assert final['pending'] == final['active_sinks'] == 0
assert final['played'] == final['observed_sink_count'] >= 20
assert final['played']+final['dropped'] == final['received']
assert sum(report['played_paths'].values()) == final['played']
for material in ('Wood', 'Sand', 'Stone', 'Water', 'Squishy'):
    assert any('/'+material+'/' in path for path in report['played_paths'])
sinks = {s['id']: s for s in final['observed_sinks']}
for sound in final['recent']:
    assert sound['minimum'] == 2 and -.2 <= sound['pitch'] <= .2
    assert .05 < sound['volume'] <= .75
    speed = struct.unpack('<f', struct.pack('<f', math.pow(2, sound['pitch'])))[0]
    assert sound['speed'] == speed
    if sound['id'] in sinks:
        assert sinks[sound['id']]['speed'] == speed
        assert sinks[sound['id']]['volume'] == sound['volume']
    assert 0 <= sound['played']-sound['scheduled'] < .2
catalog = {s['file']: s for s in json.loads((root/'assets/imported/catalog.json').read_bytes())}
for path in report['played_paths']:
    with wave.open(str(root/'assets'/path), 'rb') as wav:
        assert wav.getsampwidth() == 2 and wav.getcomptype() == 'NONE'
        pcm = wav.readframes(wav.getnframes())
        raw = b'\0\0'+struct.pack('<iii', wav.getnchannels(), wav.getframerate(), len(pcm))+pcm
    entry = catalog[path.removeprefix('imported/')]
    assert len(raw) == entry['bytes'] and hashlib.sha256(raw).hexdigest() == entry['sha256']
saved = json.loads(args.save.read_bytes())
assert saved['blast']['state']['material_audio']['next'] == final['received']+1
assert all('footsteps' not in actor for actor in saved['players'].values())
assert Image.open(root/'validation/footsteps-world.png').size == (1180, 720)
checks = dict(all_pass=True, production_authority=True,
              native_audio_sinks=final['observed_sink_count'],
              material_water_and_wet_feet_route=True,
              native_sink_volume_and_speed_match=True,
              original_pcm_and_format_hashes_match=len(report['played_paths']),
              sounds_retired=True, save_acknowledged=True,
              phase_transient_not_saved=True, waveform_recorded=False)
(root/'validation/footsteps-world-checks.json').write_text(json.dumps(checks, indent=2)+'\n', encoding='utf-8')
print(json.dumps(checks, indent=2))
