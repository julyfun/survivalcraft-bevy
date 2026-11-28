"""Actual production server: ordinary melee causes flight; restart clears source transients."""
import argparse
import json
import math
import os
from pathlib import Path
import re
import socket
import struct
import subprocess
import time
from server_probe_client import Peer,wait
from protocol_version import VERSION
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,required=True);p.add_argument('--save-dir',type=Path,required=True);a=p.parse_args()
a.save_dir.mkdir(parents=True,exist_ok=True);save=a.save_dir/'survival-fear-course-42.server.json';assert not save.exists()
def start(name,ticks):
 path=a.save_dir/f'{name}.log';log=path.open('w',encoding='utf8');proc=subprocess.Popen([str(a.binary.resolve()),'--server','127.0.0.1:0','--fear-course','--server-ticks',str(ticks),'--save-dir',str(a.save_dir.resolve())],stdout=log,stderr=subprocess.STDOUT,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
 deadline=time.monotonic()+15
 while time.monotonic()<deadline:
  text=path.read_text(encoding='utf8');assert proc.poll() is None,text;m=re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)',text)
  if m:return proc,log,('127.0.0.1',int(m[1]))
  time.sleep(.025)
 raise AssertionError('Fear server startup timeout')
def input(peer,active=False,dig=False):
 return peer.command({'Input':dict(target=None,axes=[0,0,0],yaw=0,pitch=-.23,jump=False,toggle_flight=False,toggle_crouch=False,dig=dig,use_item=False,selected=0,active=active)})
def creature():return next((c for c in owner.view.get('creatures',[]) if c['id']==900),None)
def drive(action,predicate,timeout=12):
 deadline=time.monotonic()+timeout
 while time.monotonic()<deadline:
  action()
  for peer in peers:peer.read()
  if predicate():return
  time.sleep(.015)
 raise AssertionError('Ordinary-input fear route timeout')
def pause_save():
 seq=input(owner);input(observer);wait(peers,lambda:owner.results.get(seq) is True and owner.you['acknowledged']>=seq)
 owner.saved=False;seq=owner.command('Save');wait(peers,lambda:owner.saved and owner.results.get(seq) is True);return json.loads(save.read_bytes())
def join(address):
 pair=[Peer(address,t) for t in tokens];wait(pair,lambda:all(p.welcome for p in pair));return pair
def close():
 global peers
 for peer in peers:peer.close()
 peers=[];proc.wait(timeout=30);assert proc.returncode==0;log.close()
proc,log,address=start('before-restart',450);peers=[]
try:
 initial=json.loads(save.read_bytes());tokens=[initial['players'][str(i)]['token'] for i in (1,2)]
 assert all(c.get('navigation') is None for c in initial['creatures'])
 owner,observer=join(address);peers=[owner,observer]
 drive(lambda:(input(owner,True,True),input(observer)),lambda:creature() is not None and creature()['health']<.99)
 injured=pause_save();cow=next(c for c in injured['creatures'] if c['view']['id']==900);assert 0<cow['view']['health']<1
 assert injured['players']['1']['combat']['hits']==1
 attack_rng=cow['navigation']['fear']['random'];assert set(cow['navigation']['fear'])=={'random'}
 age=owner.view['elapsed'];drive(lambda:(input(owner,True),input(observer)),lambda:owner.view['elapsed']>age+4.)
 fled=pause_save();cow=next(c for c in fled['creatures'] if c['view']['id']==900)
 samples=[c for s in owner.snapshots for c in s['creatures'] if c['id']==900]
 peak=max(c['speed'] for c in samples);displacement=math.dist(cow['view']['position'],[.5,65,0])
 assert peak>2 and displacement>5,(peak,displacement)
 assert 0<cow['view']['health']<1
 assert next(c for c in fled['creatures'] if c['view']['id']==901)['view']['health']==1
 assert all(p.you['health']==1 for p in peers)
 assert any('/Creatures/CowIdle/' in s['name'] for s in owner.material_sounds)
 left={s['tick']:s['creatures'] for s in owner.snapshots};right={s['tick']:s['creatures'] for s in observer.snapshots};common=left.keys()&right.keys();assert len(common)>90 and all(left[t]==right[t] for t in common)
 shared_voices=[(s,t) for s in owner.material_sounds for t in observer.material_sounds if s['id']==t['id'] and '/Creatures/CowIdle/' in s['name']]
 assert shared_voices
 def f32(v):return struct.unpack('<f',struct.pack('<f',v))[0]
 def listener(sound,peer):
  # Creature voice is emitted before Body integration. Pair that frame's clock
  # with the preceding authoritative position, rather than a later position.
  for previous,current in zip(peer.snapshots,peer.snapshots[1:]):
   if not 0<=sound['at']-current['game_time']<=3:continue
   d=[f32(f32(x)-f32(y)) for x,y in zip(previous['you']['position'],sound['position'])]
   distance=f32(math.sqrt(f32(f32(f32(d[0]*d[0])+f32(d[1]*d[1]))+f32(d[2]*d[2]))))
   minimum=sound['minimum'];volume=f32(minimum/f32(minimum+max(f32(2*f32(distance-minimum)),0))) if distance>minimum else 1
   if f32(sound['volume'])==volume and sound['at']==current['game_time']+min(f32(distance/120),3):return current['game_time']
  raise AssertionError(('No matching source listener frame',sound))
 for s,t in shared_voices:
  assert {k:v for k,v in s.items() if k not in ('volume','at')}=={k:v for k,v in t.items() if k not in ('volume','at')}
  assert listener(s,owner)==listener(t,observer)
 # Disconnect and resume the same player identity while the observer keeps the
 # world paused. Reusing an identity must not revive its removed body reference.
 remembered_rng=cow['navigation']['fear']['random']
 owner.close();peers=[observer]
 wait(peers,lambda:not any(p['id']==1 for p in observer.view.get('others',[])))
 owner=Peer(address,tokens[0]);peers=[owner,observer];wait(peers,lambda:owner.welcome is not None)
 age=owner.view['elapsed'];drive(lambda:(input(owner,True),input(observer)),lambda:owner.view['elapsed']>age+1.5)
 fled=pause_save();cow=next(c for c in fled['creatures'] if c['view']['id']==900)
 assert cow['navigation']['fear']['random']==remembered_rng
 recent=[c for s in owner.snapshots if s['elapsed']>age+1. for c in s['creatures'] if c['id']==900]
 assert recent and max(c['speed'] for c in recent)<2
 close();proc,log,address=start('after-restart',240);owner,observer=join(address);peers=[owner,observer];restored=pause_save()
 assert restored['elapsed']==fled['elapsed']
 for old,new in zip(fled['creatures'],restored['creatures']):assert old['navigation']==new['navigation'] and old['body']==new['body']
 age=owner.view['elapsed'];drive(lambda:(input(owner,True),input(observer)),lambda:owner.view['elapsed']>age+2.)
 final=pause_save();cow_final=next(c for c in final['creatures'] if c['view']['id']==900)
 assert cow_final['navigation']['fear']['random']==cow['navigation']['fear']['random']
 later=[c for s in owner.snapshots if s['elapsed']>age+1. for c in s['creatures'] if c['id']==900];assert later and max(c['speed'] for c in later)<2
 rogue=socket.create_connection(address,timeout=3);rogue.settimeout(3)
 forged={'Command':dict(sequence=1,tick=owner.tick,intent={'Input':dict(target=None,axes=[0,0,0],yaw=0,pitch=0,jump=False,toggle_flight=False,toggle_crouch=False,dig=False,use_item=False,selected=0,active=False,attacker=1,fear=300)})}
 for message in [{'Hello':dict(version=VERSION,name='Forged fear',token=None)},forged]:
  raw=json.dumps(message).encode();rogue.sendall(len(raw).to_bytes(4,'little')+raw)
 rejected=False
 try:
  while rogue.recv(65536):pass
  rejected=True
 except (ConnectionResetError,ConnectionAbortedError):rejected=True
 finally:rogue.close()
 assert rejected
 report=dict(protocol=VERSION,real_production_server_processes=2,independent_tcp_clients=2,initialization_before_runtime=True,post_transfer_state_injection=False,only_ordinary_input_and_save=True,one_actual_bare_hand_hit_causes_flight=True,peak_speed=peak,displacement=displacement,matching_creature_snapshot_ticks=len(common),both_peers_receive_source_cow_voice=True,per_listener_volume_and_delay_verified=True,unattacked_horse_uninjured=True,players_uninjured=True,fear_rng_saved_and_restored=True,credential_rejoin_does_not_revive_removed_attacker_body=True,attacker_state_and_forget_timer_reset_like_source=True,paused_reload_does_not_advance_world=True,forged_attacker_and_fear_disconnected=True,complete_chase_attack_or_noise_behavior_set=False)
 Path('validation/fear-server-probe.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
finally:
 for peer in peers:
  try:peer.close()
  except OSError:pass
 if proc.poll() is None:
  try:proc.wait(timeout=3)
  except subprocess.TimeoutExpired:proc.terminate();proc.wait(timeout=5)
 log.close()
