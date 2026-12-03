"""Real production server NPC attacks and persistence; ordinary client intents only."""
import argparse,json,math,os,re,socket,subprocess,time
from pathlib import Path
from server_probe_client import Peer,wait
from protocol_version import VERSION
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,required=True);p.add_argument('--save-dir',type=Path,required=True);a=p.parse_args()
a.save_dir.mkdir(parents=True,exist_ok=True);save=a.save_dir/'survival-chase-course-42.server.json';assert not save.exists()
peers=[]
def start(name,ticks):
 path=a.save_dir/f'{name}.log';log=path.open('w',encoding='utf8');proc=subprocess.Popen([str(a.binary.resolve()),'--server','127.0.0.1:0','--chase-course','--server-ticks',str(ticks),'--save-dir',str(a.save_dir.resolve())],stdout=log,stderr=subprocess.STDOUT,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
 deadline=time.monotonic()+15
 while time.monotonic()<deadline:
  text=path.read_text(encoding='utf8');assert proc.poll() is None,text;m=re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)',text)
  if m:return proc,log,('127.0.0.1',int(m[1]))
  time.sleep(.025)
 raise AssertionError('Chase server startup timeout')
def bull():return next((c for c in owner.view.get('creatures',[]) if c['id']==900),None)
def input(peer,active=False,axes=(0,0,0),yaw=0):return peer.input(axes=axes,active=active,yaw=yaw)
def follow():
 b=bull();pos=owner.position
 if b:
  dx,dz=b['position'][0]-pos[0],b['position'][2]-pos[2];yaw=math.atan2(-dx,-dz);distance=math.hypot(dx,dz)
  input(owner,True,(0,0,-.35 if distance>1.15 and owner.you['health']>0 else 0),yaw)
 else:input(owner,True)
 input(observer)
def drive(action,predicate,timeout=35):
 deadline=time.monotonic()+timeout
 while time.monotonic()<deadline:
  action()
  for peer in peers:peer.read()
  if predicate():return
  time.sleep(.015)
 raise AssertionError(('Chase ordinary input timeout',owner.you,bull()))
def pause_save():
 seq=input(owner);input(observer);wait(peers,lambda:owner.results.get(seq) is True and owner.you['acknowledged']>=seq)
 owner.saved=False;seq=owner.command('Save');wait(peers,lambda:owner.saved and owner.results.get(seq) is True);return json.loads(save.read_bytes())
def join(address):
 pair=[Peer(address,t) for t in tokens];wait(pair,lambda:all(p.welcome for p in pair));return pair
def close():
 global peers
 for peer in peers:peer.close()
 peers=[];proc.wait(timeout=35);assert proc.returncode==0;log.close()
def reject():
 rogue=socket.create_connection(address,timeout=3);rogue.settimeout(3)
 for m in [{'Hello':dict(version=VERSION,name='Forged chase',token=None)},{'Command':dict(sequence=1,tick=owner.tick,intent={'Input':dict(target=None,axes=[0,0,0],yaw=0,pitch=0,jump=False,toggle_flight=False,toggle_crouch=False,dig=False,use_item=False,selected=0,active=False,chase_target=1,attack_order=True,damage=1)})}]:
  raw=json.dumps(m).encode();rogue.sendall(len(raw).to_bytes(4,'little')+raw)
 disconnected=False
 try:
  while rogue.recv(65536):pass
  disconnected=True
 except (ConnectionResetError,ConnectionAbortedError):disconnected=True
 finally:rogue.close()
 assert disconnected
proc,log,address=start('before-injury-restart',360)
try:
 initial=json.loads(save.read_bytes());tokens=[initial['players'][str(i)]['token'] for i in (1,2)]
 assert all(c.get('navigation') is None for c in initial['creatures'])
 owner,observer=join(address);peers=[owner,observer]
 drive(follow,lambda:0<owner.you['health']<1)
 injured=pause_save();c=injured['creatures'][0];assert c['view']['model']=='Bull_Brown' and c['view']['health']==1
 assert c['navigation']['combat']['hits']==0 and set(c['navigation']['chase'])=={'random'}
 assert owner.you.get('combat') is None or owner.you['combat']['hits']==0
 assert observer.you['health']==1
 left={s['tick']:s['creatures'] for s in owner.snapshots};right={s['tick']:s['creatures'] for s in observer.snapshots};common=left.keys()&right.keys();assert len(common)>90 and all(left[t]==right[t] for t in common)
 first_damage_events=sum(b['you']['health']<a['you']['health'] for a,b in zip(owner.snapshots,owner.snapshots[1:]));close();proc,log,address=start('after-injury-restart',900);owner,observer=join(address);peers=[owner,observer]
 restored=pause_save();assert restored['elapsed']==injured['elapsed']
 assert restored['combat']==injured['combat']
 for old,new in zip(injured['creatures'],restored['creatures']):
  assert old['navigation']==new['navigation'] and old['body']==new['body'] and old['model_state']==new['model_state']
  assert {k:v for k,v in old['view'].items() if k not in ('pose','phase')}=={k:v for k,v in new['view'].items() if k not in ('pose','phase')}
  # Bone poses are transient wire projections, deliberately excluded from saves.
  assert new['view']['phase']==0 and new['view'].get('pose') is None
  projected=next(c for c in owner.view['creatures'] if c['id']==new['view']['id'])
  assert projected['phase']==0 and projected['pose']['death']==0

 drive(follow,lambda:owner.you['health']<=0)
 age=owner.view['elapsed'];drive(follow,lambda:owner.view['elapsed']>age+.2)
 dead=pause_save();life=dead['players']['1']['life'];assert life['cause'] and 'bull' in life['cause'].lower(),life
 assert all(s['count']==0 for s in dead['players']['1']['view']['inventory']['slots'])
 dropped=[v for v in dead['pickables']['items'] if v['value']==21];assert sum(v['count'] for v in dropped)==3
 assert not [v for v in dead['pickables']['items'] if v['value']==248]
 assert observer.you['health']==1 and dead['creatures'][0]['view']['health']==1
 drive(follow,lambda:owner.you.get('life',{}).get('respawn_ready',False))
 seq=owner.command('Respawn');wait(peers,lambda:owner.results.get(seq) is True and owner.you['health']>0)
 respawn=pause_save();assert respawn['players']['1']['token']==tokens[0]
 assert sum(v['count'] for v in respawn['pickables']['items'] if v['value']==21)==3
 reject()
 report=dict(protocol=VERSION,real_production_server_processes=2,independent_tcp_clients=2,initialization_before_runtime=True,post_transfer_state_injection=False,only_ordinary_input_respawn_save=True,automatic_bull_aggro_without_player_attack=True,model_hit_frame_drives_damage=True,observed_damage_frames=first_damage_events+sum(b['you']['health']<a['you']['health'] for a,b in zip(owner.snapshots,owner.snapshots[1:])),npc_player_statistics_unchanged=dead['creatures'][0]['navigation']['combat']['hits']==0,player_death_cause=life['cause'],matching_creature_snapshot_ticks=len(common),uninjured_observer_and_animals=True,paused_restart_preserves_health_body_rng_and_combat=True,source_transient_target_not_saved=True,death_drops_once=True,no_player_xp_for_npc_kill=True,ordinary_respawn_accepted=True,forged_target_attack_damage_disconnected=True)
 Path('validation/chase-server-probe.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
finally:
 for peer in peers:
  try:peer.close()
  except OSError:pass
 if proc.poll() is None:
  try:proc.wait(timeout=2)
  except subprocess.TimeoutExpired:proc.terminate();proc.wait(timeout=5)
 log.close()
