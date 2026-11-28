"""Inspect native fatigue/recovery screenshots, real panting sink and saved physiology."""
import argparse
import hashlib
import json
from pathlib import Path
import struct
import wave
from PIL import Image

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--save', type=Path, required=True)
args = parser.parse_args()
root = Path(__file__).resolve().parents[1]
r = json.loads((root/'validation/metabolism-world-report.json').read_bytes())
assert r['production_authority'] and r['initial_stamina'] == 1
assert not r['post_transfer_state_injection'] and not r['render_or_sound_injection']
assert r['minimum_stamina'] < .06 and r['tired_stamina'] < .18
assert r['recovered_stamina'] > .8
assert r['tired_walk_distance'] > .5 and r['recovered_walk_distance'] > 1.2*r['tired_walk_distance']
audio = r['audio']
assert audio['started'] == audio['stopped'] == 1 and audio['observed_sink_frames'] > 20
sink = audio['last_sink']
assert sink['volume'] == sink['server_volume'] and sink['speed'] == sink['server_speed']
saved = json.loads(args.save.read_bytes())
assert len(saved['players']) == 1
actor = next(iter(saved['players'].values()))
assert set(actor['metabolism']) == {'stamina', 'satiation', 'random'}
assert actor['metabolism']['stamina'] > .75 and not actor['view']['metabolism']['breath']['playing']
assert all(struct.pack('<f', x) == struct.pack('<f', y) for x, y in zip(actor['view']['position'], r['landed']))
assert actor['body']['profile']['walk'] == 3.1
assert r['save_acknowledged'] and not r['waveform_recorded'] and not r['original_gpu_pixel_comparison']
images = []
for name in ('metabolism-tired-world.png', 'metabolism-recovered-world.png'):
    with Image.open(root/'validation'/name) as picture:
        assert picture.size == (1180, 720)
        assert len(picture.convert('RGB').getcolors(maxcolors=1180*720)) > 1000
        images.append(hashlib.sha256(picture.tobytes()).hexdigest())
assert images[0] != images[1]
catalog = {entry['file']: entry for entry in json.loads((root/'assets/imported/catalog.json').read_bytes())}
with wave.open(str(root/'assets/imported/Audio/HumanPanting.wav'), 'rb') as wav:
    assert wav.getsampwidth() == 2 and wav.getcomptype() == 'NONE'
    pcm = wav.readframes(wav.getnframes())
    original = b'\0\0'+struct.pack('<iii', wav.getnchannels(), wav.getframerate(), len(pcm))+pcm
entry = catalog['Audio/HumanPanting.wav']
assert len(original) == entry['bytes'] and hashlib.sha256(original).hexdigest() == entry['sha256']
report = dict(all_pass=True, ordinary_full_stamina_start=True, normal_input_fatigue_and_recovery=True,
              tire_and_recover_native_images=True, native_panting_loop_started_and_stopped=True,
              actual_sink_frames=audio['observed_sink_frames'], sink_properties_match_authority=True,
              recovered_walk_ratio=r['recovered_walk_distance']/r['tired_walk_distance'],
              original_soundbuffer_pcm_and_format_hash_match=True,
              authoritative_state_omits_transient_orders_modifier_and_loop=True, acknowledged_save_matches_replica=True,
              original_base_walk_profile_retained=True, original_gpu_pixel_comparison=False,
              waveform_recorded=False)
(root/'validation/metabolism-world-checks.json').write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
print(json.dumps(report, indent=2))
