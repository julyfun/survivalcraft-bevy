"""Check actual autonomous native route, acknowledged save and device sound payloads."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import struct
import wave
from PIL import Image
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--save',type=Path,required=True);a=p.parse_args()
r=json.loads(Path('validation/behavior-navigation-native-report.json').read_bytes());saved=json.loads(a.save.read_bytes())
assert r['initialization_before_runtime'] and not r['post_transfer_state_injection'] and r['only_ordinary_input_and_save']
assert r['confirmed_save'] and r['autonomous_server_movement'] and r['player_health']==1
assert r['high_level_grazing_target_still_legacy'] is False and r['original_walk_look_pair']
assert r['peaks_feet_y'][0]>=66 and max(r['peaks_feet_y'][1:])<65.01
states=[{c['id']:c for c in s['creatures']} for s in r['states']]
assert states[0][910]['position'][1]>65.7 and states[1][910]['position'][2]<-2.8
assert states[2][938]['position'][2]>-.8 and states[2][997]['position'][2]>-.1
assert all(c['health']==1 for state in states for c in state.values())
for c in saved['creatures']:
 assert set(c['navigation']) <= {'pilot_random','motion_random','rotation','behavior','voice'}
 assert set(c['navigation']['behavior']) == {'walk_random','look_random','path_random','model_random'}
 assert abs(sum(v*v for v in c['navigation']['rotation'])-1)<.001
images=[]
for name in r['images']:
 with Image.open(name) as pic:
  assert pic.size==(1180,720);pic=pic.convert('RGB');assert len(pic.getcolors(1180*720))>1000;images.append(hashlib.sha256(pic.tobytes()).hexdigest())
assert len(set(images))==3
audio=r['audio'];assert audio['observed_sink_count']>=1 and audio['pending']==0
sinks={v['id']:v for v in audio['observed_sinks']};paths=set();catalog={v['file']:v for v in json.loads(Path('assets/imported/catalog.json').read_bytes())}
for sound in audio['recent']:
 speed=struct.unpack('<f',struct.pack('<f',math.pow(2,sound['pitch'])))[0];assert sound['speed']==max(.5,min(2,speed))
 if sound['id'] in sinks:assert sinks[sound['id']]['speed']==sound['speed'] and sinks[sound['id']]['volume']==sound['volume']
 name=sound['path'];paths.add(name)
 with wave.open(str(Path('assets')/name),'rb') as wav:
  assert wav.getsampwidth()==2 and wav.getcomptype()=='NONE';pcm=wav.readframes(wav.getnframes());raw=b'\0\0'+struct.pack('<iii',wav.getnchannels(),wav.getframerate(),len(pcm))+pcm
 entry=catalog[name.removeprefix('imported/')];assert len(raw)==entry['bytes'] and hashlib.sha256(raw).hexdigest()==entry['sha256']
report=dict(ordinary_input_and_confirmed_save_only=True,autonomous_one_metre_obstacle_crossed=True,maximum_feet_y=r['peaks_feet_y'][0],two_metre_wall_not_crossed=True,cactus_avoided_without_injury=True,three_native_images_distinct=True,actual_audio_sinks=audio['observed_sink_count'],device_volume_and_pitch_match=True,original_pcm_and_format_hashes_match=len(paths),navigation_transients_not_saved=True,high_level_target_generator_still_legacy=False,complete_animal_ai=False,original_framebuffer_compared=False)
Path('validation/behavior-navigation-native-checks.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
