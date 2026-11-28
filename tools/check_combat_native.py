"""Check real melee capture, source font atlas and actual audio sink/PCM records."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import struct
import wave
from PIL import Image

p=argparse.ArgumentParser(description=__doc__);p.add_argument('--save',type=Path,required=True);a=p.parse_args()
r=json.loads(Path('validation/combat-native-report.json').read_bytes());save=json.loads(a.save.read_bytes())
assert r['initialization_before_runtime'] and r['only_ordinary_input_and_save'] and not r['post_transfer_state_injection']
assert r['confirmed_save'] and r['server_selects_target_and_damage'] and r['player_health']==1
assert len(r['experience_ids'])==3 and r['hit_values_received']>=2
states=r['states'];assert [s['phase'] for s in states]==[0,1,2]
target=lambda s:next(c for c in s['creatures'] if c['id']==900)
assert 0<target(states[0])['health']<1 and target(states[0])['pose']['injury']>0
assert target(states[1])['health']==0 and target(states[1])['pose']['death']>.5
assert states[0]['glyphs']>0 and states[1]['glyphs']>0
assert all(c['health']==1 for s in states for c in s['creatures'] if c['id']!=900)
assert save['players']['1']['combat']['kills']==1
digests=[]
for name in r['images']:
 with Image.open(name) as pic:
  assert pic.size==(1180,720);rgb=pic.convert('RGB');assert len(rgb.getcolors(1180*720))>1000;digests.append(hashlib.sha256(rgb.tobytes()).hexdigest())
assert len(set(digests))==3
font=json.loads(Path('src/data/hit-font24.json').read_bytes())
with Image.open('assets/imported/Fonts/Pericles18.png') as atlas:
 assert atlas.size==(font['texture_width'],font['texture_height'])
 assert hashlib.sha256(atlas.convert('RGBA').tobytes()).hexdigest()==font['texture_rgba_sha256']
audio=r['audio'];assert audio['observed_sink_count']>0
catalog={v['file']:v for v in json.loads(Path('assets/imported/catalog.json').read_bytes())}
sinks={v['id']:v for v in audio['observed_sinks']};paths=set();actual=set()
for sound in audio['recent']:
 speed=struct.unpack('<f',struct.pack('<f',math.pow(2,sound['pitch'])))[0]
 assert sound['speed']==max(.5,min(2,speed))
 if sound['id'] in sinks:
  assert sinks[sound['id']]['speed']==sound['speed'] and sinks[sound['id']]['volume']==sound['volume'];actual.add(sound['path'])
 name=sound['path'];paths.add(name)
 with wave.open(str(Path('assets')/name),'rb') as wav:
  assert wav.getsampwidth()==2 and wav.getcomptype()=='NONE';pcm=wav.readframes(wav.getnframes());raw=b'\0\0'+struct.pack('<iii',wav.getnchannels(),wav.getframerate(),len(pcm))+pcm
 original=catalog[name.removeprefix('imported/')];assert len(raw)==original['bytes'] and hashlib.sha256(raw).hexdigest()==original['sha256']
assert 'imported/Audio/Swoosh.wav' in actual and any('/Impacts/Body/' in name for name in actual)
report=dict(ordinary_input_and_confirmed_save_only=True,injury_death_and_three_experience_pickables=True,original_font_atlas_rgba_hash_matches=True,three_native_images_distinct=True,actual_audio_sinks=audio['observed_sink_count'],actual_swoosh_and_body_impact_sinks=True,native_sink_volume_and_speed_match=True,original_pcm_and_format_hashes_match=len(paths),original_framebuffer_compared=False,source_device_waveform_compared=False,animal_attack_or_aggro_complete=False)
Path('validation/combat-native-checks.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
