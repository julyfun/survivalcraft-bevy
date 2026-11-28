"""Read saved native observations, original PCM payloads, and server save fields."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import struct
import wave
from PIL import Image
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--save',type=Path,required=True);a=p.parse_args()
r=json.loads(Path('validation/behavior-native-report.json').read_bytes());save=json.loads(a.save.read_bytes())
assert r['initialization_before_runtime'] and r['only_ordinary_input_and_save'] and not r['post_transfer_state_injection']
assert r['confirmed_save'] and r['legacy_circle_target_removed'] and r['player_health']==1
assert r['maximum_displacement']>3 and r['head_range'][1]-r['head_range'][0]>.2
assert all(c['health']==1 for s in r['states'] for c in s['creatures'])
assert all(c['view']['health']==1 for c in save['creatures'])
for c in save['creatures']:
 assert set(c['navigation']['behavior'])=={'walk_random','look_random','path_random','model_random'}
 if 'voice' in c['navigation']:assert set(c['navigation']['voice'])=={'random'}
digests=[]
for name in r['images']:
 with Image.open(name) as pic:
  assert pic.size==(1180,720);pic=pic.convert('RGB');assert len(pic.getcolors(1180*720))>1000;digests.append(hashlib.sha256(pic.tobytes()).hexdigest())
assert len(set(digests))==3
assert r['actual_voice_sinks'] and r['audio']['observed_sink_count']>=len(r['actual_voice_sinks'])
assert r['audio']['pending']==0
events={v['id']:v for v in r['voice_events']};assert all(i in events for i in r['actual_voice_sinks'])
sinks={s['id']:s for s in r['audio']['observed_sinks']};paths=set();catalog={v['file']:v for v in json.loads(Path('assets/imported/catalog.json').read_bytes())}
for sound in list(r['audio']['recent'])+list(events.values()):
 speed=struct.unpack('<f',struct.pack('<f',math.pow(2,sound['pitch'])))[0];assert sound['speed']==max(.5,min(2,speed))
 if sound['id'] in sinks:assert sinks[sound['id']]['speed']==sound['speed'] and sinks[sound['id']]['volume']==sound['volume']
 path=sound['path'];paths.add(path)
 with wave.open(str(Path('assets')/path),'rb') as wav:
  assert wav.getsampwidth()==2 and wav.getcomptype()=='NONE';pcm=wav.readframes(wav.getnframes());raw=b'\0\0'+struct.pack('<iii',wav.getnchannels(),wav.getframerate(),len(pcm))+pcm
 original=catalog[path.removeprefix('imported/')];assert len(raw)==original['bytes'] and hashlib.sha256(raw).hexdigest()==original['sha256']
report=dict(ordinary_input_and_confirmed_save_only=True,actual_walking_and_random_head_motion=True,maximum_displacement=r['maximum_displacement'],head_range=r['head_range'],all_animals_and_player_healthy=True,three_native_images_distinct=True,actual_audio_sinks=r['audio']['observed_sink_count'],actual_creature_voice_sinks=len(r['actual_voice_sinks']),original_pcm_and_format_hashes_match=len(paths),behavior_and_voice_transients_not_saved=True,legacy_circle_target_removed=True,full_behavior_set_and_path_search_complete=False,original_framebuffer_compared=False,source_device_waveform_compared=False)
Path('validation/behavior-native-checks.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
