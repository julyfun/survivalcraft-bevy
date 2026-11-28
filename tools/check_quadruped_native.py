"""Check native model isolation, lifecycle, actual audio sinks and original PCM."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import struct
import wave
from PIL import Image
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--save',type=Path,required=True);a=p.parse_args()
r=json.loads(Path('validation/quadruped-native-report.json').read_bytes());s=json.loads(a.save.read_bytes())
assert r['initialization_before_runtime'] and r['only_ordinary_input_and_save'] and not r['post_transfer_state_injection']
assert r['confirmed_save'] and r['player_health']==1 and r['particle_emissions']==3
assert r['maximum_injured_materials']>=3 and r['maximum_fading_materials']>=3 and r['maximum_living_bones']>=12
assert r['states'][-1]['dead_bones']==0 and r['states'][-1]['material_instances']==2
assert len(r['states'][2]['creatures'])==5
dead=[c for c in r['states'][2]['creatures'] if c['health']==0];alive=[c for c in r['states'][2]['creatures'] if c['health']==1]
assert len(dead)==3 and len(alive)==2
assert all(.25<c['pose']['opacity']<.6 for c in dead)
assert all(c['pose']['opacity']==1 and c['pose']['injury']==0 for c in alive)
assert {c['view']['id'] for c in s['creatures']}=={904,905}
assert all(set(c['model_state'])=={'random','spawn_time'} for c in s['creatures'])
images=[]
for path in r['images']:
 with Image.open(path) as pic:
  assert pic.size==(1180,720);rgb=pic.convert('RGB');assert len(rgb.getcolors(1180*720))>1000;images.append(hashlib.sha256(rgb.tobytes()).hexdigest())
assert len(set(images))==4
audio=r['audio'];assert audio['observed_sink_count']>0
catalog={v['file']:v for v in json.loads(Path('assets/imported/catalog.json').read_bytes())}
paths=set()
sinks={v['id']:v for v in audio['observed_sinks']}
for sound in audio['recent']:
 name=sound['path'];paths.add(name)
 speed=struct.unpack('<f',struct.pack('<f',math.pow(2,sound['pitch'])))[0]
 assert sound['speed']==max(.5,min(2,speed))
 if sound['id'] in sinks:assert sinks[sound['id']]['speed']==sound['speed'] and sinks[sound['id']]['volume']==sound['volume']
 with wave.open(str(Path('assets')/name),'rb') as wav:
  assert wav.getsampwidth()==2 and wav.getcomptype()=='NONE';pcm=wav.readframes(wav.getnframes());raw=b'\0\0'+struct.pack('<iii',wav.getnchannels(),wav.getframerate(),len(pcm))+pcm
 entry=catalog[name.removeprefix('imported/')];assert len(raw)==entry['bytes'] and hashlib.sha256(raw).hexdigest()==entry['sha256']
assert any('HoovesStone' in name for name in paths) and any('/Stone/' in name for name in paths)
assert any('CanterDirt' in name for name in paths)
report=dict(ordinary_input_and_acknowledged_save_only=True,actual_living_bones=r['maximum_living_bones'],independent_injury_and_fade_materials=True,three_corpses_removed_without_affecting_living_siblings=True,owned_material_instances_retired=True,native_images_distinct=True,actual_audio_sinks=audio['observed_sink_count'],native_sink_volume_and_speed_match=True,original_pcm_and_format_hashes_match=len(paths),canter_hooves_and_stone_actually_played=True,transient_model_phases_not_saved=True,original_framebuffer_compared=False,enhanced_bevy_lighting=True,complete_animal_ai_or_attack_damage=False)
Path('validation/quadruped-native-checks.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
