"""Production TCP melee, range/occlusion, death/respawn and actual restarts."""
import argparse
import json
import math
import os
from pathlib import Path
import re
import subprocess
import socket
import time
from server_probe_client import Peer,wait
from protocol_version import VERSION
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,required=True);p.add_argument('--save-dir',type=Path,required=True);a=p.parse_args()
a.save_dir.mkdir(parents=True,exist_ok=True);save=a.save_dir/'survival-combat-course-42.server.json';assert not save.exists()
def start(name,ticks):
 path=a.save_dir/f'{name}.log';log=path.open('w',encoding='utf8');proc=subprocess.Popen([str(a.binary.resolve()),'--server','127.0.0.1:0','--combat-course','--server-ticks',str(ticks),'--save-dir',str(a.save_dir.resolve())],stdout=log,stderr=subprocess.STDOUT,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
 deadline=time.monotonic()+15
 while time.monotonic()<deadline:
  text=path.read_text(encoding='utf8');assert proc.poll() is None,text;m=re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)',text)
  if m:return proc,log,('127.0.0.1',int(m[1]))
  time.sleep(.025)
 raise AssertionError('Combat server startup timeout')
def input(peer,active=False,dig=False,yaw=0,pitch=-.23,axes=(0,0,0)):
 return peer.command({'Input':dict(target=None,axes=axes,yaw=yaw,pitch=pitch,jump=False,toggle_flight=False,toggle_crouch=False,dig=dig,use_item=False,selected=0,active=active)})
def drive(action,predicate,timeout=12):
 deadline=time.monotonic()+timeout
 while time.monotonic()<deadline:
  action()
  for peer in peers:peer.read()
  if predicate():return
  time.sleep(.015)
 raise AssertionError('Combat ordinary-input route timeout')
def creature(i):return next((c for c in owner.view.get('creatures',[]) if c['id']==i),{'health':1})
def pause_save():
 seq=input(owner);input(observer);wait(peers,lambda:owner.results.get(seq) is True and owner.you['acknowledged']>=seq)
 owner.saved=False;seq=owner.command('Save');wait(peers,lambda:owner.saved and owner.results.get(seq) is True);return json.loads(save.read_bytes())
def join(address):
 pair=[Peer(address,t) for t in tokens];wait(pair,lambda:all(p.welcome for p in pair));return pair
def close():
 global peers
 for peer in peers:peer.close()
 peers=[];proc.wait(timeout=40);assert proc.returncode==0;log.close()
def idle_drive():input(owner,active=True);input(observer)
def weapon_wear(state):
 actor=state['players']['1'];slot=actor['view']['inventory']['slots'][0]
 metadata=json.loads(Path('src/data/item-damage24.json').read_bytes())['items'][124]
 assert slot['count']==1 and slot['value']&1023==124
 assert (slot['value']>>(14+metadata['shift']))&metadata['mask']==actor['combat']['hits']
def reject_forgery(message):
 rogue=socket.create_connection(address,timeout=3);rogue.settimeout(3)
 for value in [{'Hello':dict(version=VERSION,name='Invalid combat input',token=None)},message]:
  raw=json.dumps(value).encode();rogue.sendall(len(raw).to_bytes(4,'little')+raw)
 rejected=False
 try:
  while rogue.recv(65536):pass
  rejected=True
 except (ConnectionResetError,ConnectionAbortedError):rejected=True
 finally:rogue.close()
 assert rejected,'Forged combat message was not disconnected'

proc,log,address=start('before-restart',180);peers=[]
try:
 initial=json.loads(save.read_bytes());tokens=[initial['players'][str(i)]['token'] for i in (1,2)]
 assert initial.get('combat') is None and initial['players']['1'].get('combat') is None
 owner,observer=join(address);peers=[owner,observer]
 drive(lambda:(input(owner,active=True,dig=True),input(observer)),lambda:creature(900)['health']<.95)
 first=pause_save();assert first['players']['1']['combat']['hits']>=1;weapon_wear(first)
 assert {s['name'] for s in owner.material_sounds}&{'Audio/Swoosh'}
 assert any('/Impacts/Body/' in s['name'] for s in owner.material_sounds)
 assert owner.hit_values and observer.hit_values
 assert first['players']['1']['combat'].get('last') is None and 'dig_blocked' not in first['players']['1']['combat']
 close();proc,log,address=start('after-injury-restart',1000)
 owner,observer=join(address);peers=[owner,observer];restored=pause_save()
 assert restored['elapsed']==first['elapsed'] and restored['combat']==first['combat']
 for i in (1,2):assert restored['players'][str(i)].get('combat')==first['players'][str(i)].get('combat')
 assert restored['creatures'][0]['view']['health']==first['creatures'][0]['view']['health']
 assert not owner.hit_values and not observer.hit_values
 drive(lambda:(input(owner,active=True,dig=True),input(observer)),lambda:creature(900)['health']<=0)
 age=owner.view['elapsed'];drive(idle_drive,lambda:owner.view['elapsed']>age+.2)
 killed=pause_save();assert killed['players']['1']['combat']['kills']==1
 xp=[v for v in killed['pickables']['items'] if v['value']==248];assert len(xp)==3
 # Holding attack on the corpse may wear the weapon, but never awards XP twice.
 age=owner.view['elapsed'];drive(lambda:(input(owner,active=True,dig=True),input(observer)),lambda:owner.view['elapsed']>age+1.)
 corpse=pause_save();assert corpse['players']['1']['combat']['kills']==1
 assert len({v['id'] for s in owner.snapshots for v in s['pickables'] if v['value']==248})==3
 damage_before=corpse['players']['1']['combat']['attempts']
 # Walk sideways normally. The second cow is within ray reach, beyond melee reach.
 drive(lambda:(input(owner,active=True,axes=(1,0,0)),input(observer)),lambda:owner.position[0]>=4.45)
 age=owner.view['elapsed'];drive(lambda:(input(owner,active=True,dig=True),input(observer)),lambda:owner.view['elapsed']>age+.5)
 out_of_range=pause_save();assert creature(901)['health']==1 and out_of_range['players']['1']['combat']['attempts']==damage_before
 drive(lambda:(input(owner,active=True,axes=(1,0,0)),input(observer)),lambda:owner.position[0]>=8.45)
 age=owner.view['elapsed'];drive(lambda:(input(owner,active=True,dig=True),input(observer)),lambda:owner.view['elapsed']>age+.3)
 occluded=pause_save();assert creature(902)['health']==1 and occluded['players']['1']['combat']['attempts']==damage_before
 # A second actual player exercises armor, health/death and the normal Respawn intent.
 drive(lambda:(input(owner,active=True,axes=(-1,0,0)),input(observer)),lambda:owner.position[0]<=4.45)
 def pvp():
  dx=observer.position[0]-owner.position[0];dz=observer.position[2]-owner.position[2]
  yaw=math.atan2(-dx,-dz);input(owner,active=True,dig=True,yaw=yaw,pitch=-.12)
  input(observer,active=True,axes=(1 if dx<0 else -1,0,0))
 drive(pvp,lambda:observer.you['health']<=0)
 age=owner.view['elapsed'];drive(idle_drive,lambda:owner.view['elapsed']>age+.2)
 dead=pause_save();weapon_wear(dead);assert dead['players']['2']['view']['health']==0 and dead['players']['2']['life']['death_tick'] is not None
 dead_pickables=[v['id'] for v in dead['pickables']['items']];assert dead['players']['1']['combat']['kills']==2
 left={s['tick']:s['creatures'] for s in owner.snapshots};right={s['tick']:s['creatures'] for s in observer.snapshots};common=left.keys()&right.keys();assert len(common)>200 and all(left[t]==right[t] for t in common)
 shared=[v for v in owner.hit_values if v in observer.hit_values];assert len(shared)>=5
 close();proc,log,address=start('dead-player-restart',180)
 owner,observer=join(address);peers=[owner,observer];reloaded=pause_save()
 assert reloaded['players']['2']['view']['health']==0 and not owner.hit_values and not observer.hit_values
 assert [v['id'] for v in reloaded['pickables']['items']]==dead_pickables
 wait(peers,lambda:observer.you['life']['respawn_ready'])
 seq=observer.command('Respawn');wait(peers,lambda:observer.results.get(seq) is True and observer.you['health']==1)
 final=pause_save();assert final['players']['1']['combat']['kills']==2 and final['players']['2']['view']['health']==1
 for field in ('health','damage'):
  payload=dict(target=None,axes=[0,0,0],yaw=0,pitch=0,jump=False,toggle_flight=False,toggle_crouch=False,dig=False,use_item=False,selected=0,active=False)
  payload[field]=100
  reject_forgery({'Command':dict(sequence=1,tick=owner.tick,intent={'Input':payload})})
 reject_forgery({'HitValue':dict(text='999',position=[0,0,0],velocity=[0,0,0],at=0)})
 after_forgery=pause_save();assert after_forgery['players']['1']['combat']==final['players']['1']['combat']
 assert after_forgery['creatures']==final['creatures']
 r=dict(forged_health_damage_and_hit_value_disconnected=True,protocol=VERSION,real_production_server_processes=3,independent_tcp_clients=2,initialization_before_runtime=True,post_transfer_state_injection=False,only_ordinary_input_and_save_and_respawn=True,server_selected_melee_target=True,source_two_metre_reach_and_wall_occlusion=True,actual_owner_swoosh_and_body_impact=True,shared_readonly_hit_values=len(shared),matching_creature_snapshot_ticks=len(common),weapon_damage_on_hits=True,exactly_three_npc_experience_pickables=True,corpse_does_not_repeat_rewards=True,injured_state_and_rng_preserved_by_actual_restart=True,player_armor_damage_death_and_authoritative_respawn=True,dead_player_restart_does_not_repeat_drops=True,no_old_hit_value_replay=True,animal_chase_and_flee_reactions_complete=False)
 Path('validation/combat-server-probe.json').write_text(json.dumps(r,indent=2)+'\n',encoding='utf8');print(json.dumps(r,indent=2))
finally:
 for peer in peers:
  try:peer.close()
  except OSError:pass
 if proc.poll() is None:
  try:proc.wait(timeout=3)
  except subprocess.TimeoutExpired:proc.terminate();proc.wait(timeout=5)
 log.close()
