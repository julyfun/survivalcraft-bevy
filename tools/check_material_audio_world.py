"""Normal mining -> authority sound -> native AudioSink. No waveform recording claim."""
import argparse
import hashlib
import json
from pathlib import Path
import math
import struct
import wave
import numpy as np
from PIL import Image

root = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--save', type=Path, required=True)
args = p.parse_args()
r = json.loads((root/'validation/material-audio-world-report.json').read_text(encoding='utf-8'))
assert r['production_authority'] and not r['sound_injection'] and not r['render_injection']
assert not r['post_transfer_pose_injection'] and r['save_acknowledged']
f = r['final']
assert f['received'] == f['played'] == f['observed_sink_count'] == 13
assert f['dropped'] == f['pending'] == f['active_sinks'] == 0
assert r['camera'] == [.5, 66.54875183105469, 4.5]
assert [e['id'] for e in f['recent']] == list(range(1, 14))
sinks = {e['id']: e for e in f['observed_sinks']}
catalog = {e['file']: e for e in json.loads((root/'assets/imported/catalog.json').read_text(encoding='utf-8'))}
curve = json.loads((root/'tests/fixtures/miner24/reference.json').read_text(encoding='utf-8'))
glass = next(c for c in curve['cases'] if c['name'] == 'glass-bare-30hz')
times = [e['time'] for e in glass['frames'] if e['created_counts'] or e['result']]
camera = np.asarray(r['camera'], dtype=np.float32)
delta = camera-np.asarray([0, 66, 1], dtype=np.float32)
squared = np.float32(np.float32(delta[0]*delta[0]+delta[1]*delta[1])+delta[2]*delta[2])
delay = float(np.float32(np.float32(math.sqrt(float(squared)))/np.float32(120)))
offset = f['recent'][0]['scheduled']-delay-times[0]
paths = set()
for i, e in enumerate(f['recent']):
    assert e['path'].startswith('imported/Audio/Impacts/Glass/ImpactGlass') and e['path'].endswith('.wav')
    paths.add(e['path'])
    assert e['position'] == [0, 66, 1]  # Source integer cell, separate particle hitpoint.
    assert f['default_sound_volume']==.5
    assert e['volume'] == (.25 if i < 12 else .5)
    assert e['minimum'] == (5 if i < 12 else 10)
    assert -.2 <= e['pitch'] <= .2
    expected = float(np.float32(math.pow(2, e['pitch'])))
    assert e['speed'] == expected == sinks[e['id']]['speed']
    assert sinks[e['id']]['volume'] == e['volume']
    assert abs(e['scheduled']-(offset+times[i]+delay)) < 1e-8
    assert 0 <= e['played']-e['scheduled'] < .15
for path in paths:
    relative = path.removeprefix('imported/')
    # Catalog hashes the original SoundBuffer payload, not the exported WAV
    # container. Reconstruct its actual two flags / format / PCM layout.
    with wave.open(str(root/'assets'/path), 'rb') as wav:
        assert wav.getsampwidth() == 2 and wav.getcomptype() == 'NONE'
        pcm = wav.readframes(wav.getnframes())
        raw = b'\0\0'+struct.pack('<iii', wav.getnchannels(), wav.getframerate(), len(pcm))+pcm
    assert len(raw) == catalog[relative]['bytes']
    assert hashlib.sha256(raw).hexdigest() == catalog[relative]['sha256']
assert Image.open(root/'validation/material-audio-world.png').size == (1180, 720)
saved = json.loads(args.save.read_text(encoding='utf-8'))
assert saved['blast']['state']['material_audio']['next'] == 14
assert dict((tuple(p), v) for p, v in saved['edits'])[(0, 66, 1)] == 0
report = dict(all_pass=True, production_authority=True, native_audio_sinks=13,
              source_partial_volume=.5, source_completion_volume=1,
              integer_cell_sound_position=True, source_delay=delay,
              native_sink_volume_and_speed_match=True, pcm_and_format_match_original_payload_hash=True,
              distinct_glass_variants=len(paths), sounds_retired=True, save_acknowledged=True,
              waveform_recorded=False, paths=sorted(paths))
(root/'validation/material-audio-world-checks.json').write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
print(json.dumps(report, indent=2))
