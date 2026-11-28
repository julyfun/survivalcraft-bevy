"""Verify normal-input chase captures, transient saves, real audio sinks and PCM."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import struct
import wave
from PIL import Image
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--save',type=Path,required=True);a=p.parse_args()
r=json.loads(Path('validation/chase-native-report.json').read_bytes());save=json.loads(a.save.read_bytes())
assert r['initialization_before_runtime'] and r['ordinary_input_respawn_and_save'] and not r['post_transfer_state_injection']
assert r['confirmed_save'] and [s['phase'] for s in r['states']]==[0,1,2]
assert 0<r['states'][0]['health']<1 and r['states'][1]['health']==0 and r['states'][2]['health']>0
assert all(c['health']==1 for state in r['states'] for c in state['creatures'])
assert save['players']['1']['view']['health']>0
assert save['creatures'][0]['navigation']['combat']['hits']==0
for c in save['creatures']:
 if 'chase' in c.get('navigation',{}):assert set(c['navigation']['chase'])=={'random'}
images=[]
for path in r['images']:
 with Image.open(path) as pic:
  assert pic.size==(1180,720);rgb=pic.convert('RGB');assert len(rgb.getcolors(1180*720))>1000;images.append(hashlib.sha256(rgb.tobytes()).hexdigest())
assert len(set(images))==3
audio=r['audio'];assert audio['observed_sink_count']>0
sinks={s['id']:s for s in audio['observed_sinks']};catalog={v['file']:v for v in json.loads(Path('assets/imported/catalog.json').read_bytes())};paths=set();actual=set()
f32=lambda x:struct.unpack('<f',struct.pack('<f',x))[0]
for sound in audio['recent']:
 speed=f32(math.pow(2,f32(sound['pitch'])));assert f32(sound['speed'])==max(.5,min(2,speed))
 if sound['id'] in sinks:
  assert f32(sinks[sound['id']]['speed'])==f32(sound['speed']) and f32(sinks[sound['id']]['volume'])==f32(sound['volume']);actual.add(sound['path'])
 path=sound['path'];paths.add(path)
 with wave.open(str(Path('assets')/path),'rb') as wav:
  assert wav.getsampwidth()==2 and wav.getcomptype()=='NONE';pcm=wav.readframes(wav.getnframes());raw=b'\0\0'+struct.pack('<iii',wav.getnchannels(),wav.getframerate(),len(pcm))+pcm
 original=catalog[path.removeprefix('imported/')];assert len(raw)==original['bytes'] and hashlib.sha256(raw).hexdigest()==original['sha256']
assert any('/Impacts/Body/' in path for path in actual)
bull_attack=json.loads(Path('src/data/fear24.json').read_bytes())['profiles']['Bull_Brown']['attack']
assert any('/'+bull_attack+'/' in path for path in actual)
report=dict(ordinary_input_respawn_and_confirmed_save_only=True,automatic_aggro_injury_death_respawn=True,animals_uninjured=True,three_native_images_distinct=True,actual_audio_sinks=audio['observed_sink_count'],actual_bull_voice_and_body_impact_sinks=True,native_sink_volume_and_speed_match=True,original_pcm_and_format_hashes_match=len(paths),chase_transients_not_saved=True,original_framebuffer_compared=False,source_device_waveform_compared=False,complete_behavior_set=False)
Path('validation/chase-native-checks.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
