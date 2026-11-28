"""Actual production processes: autonomous one-metre jump, blocked routes and reload."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import time
from server_probe_client import Peer,wait
from protocol_version import VERSION
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,required=True);p.add_argument('--save-dir',type=Path,required=True);a=p.parse_args()
a.save_dir.mkdir(parents=True,exist_ok=True);save=a.save_dir/'survival-navigation-course-42.server.json';assert not save.exists()
def start(name,ticks):
 path=a.save_dir/f'{name}.log';log=path.open('w',encoding='utf8');proc=subprocess.Popen([str(a.binary.resolve()),'--server','127.0.0.1:0','--navigation-course','--server-ticks',str(ticks),'--save-dir',str(a.save_dir.resolve())],stdout=log,stderr=subprocess.STDOUT,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
 deadline=time.monotonic()+15
 while time.monotonic()<deadline:
  text=path.read_text(encoding='utf8');assert proc.poll() is None,text;m=re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)',text)
  if m:return proc,log,('127.0.0.1',int(m[1]))
  time.sleep(.025)
 raise AssertionError('Navigation server startup timeout')
def drive(predicate,timeout=15):
 deadline=time.monotonic()+timeout
 while time.monotonic()<deadline:
  owner.input(active=True);observer.input()
  for peer in peers:peer.read()
  if predicate():return
  time.sleep(.015)
 raise AssertionError('Autonomous navigation route timeout')
def creatures():return {c['id']:c for c in owner.view.get('creatures',[])}
def pause_save():
 seq=owner.input();observer.input();wait(peers,lambda:owner.results.get(seq) is True and owner.you['acknowledged']>=seq)
 owner.saved=False;seq=owner.command('Save');wait(peers,lambda:owner.saved and owner.results.get(seq) is True);return json.loads(save.read_bytes())
proc,log,address=start('before-restart',420);peers=[]
try:
 initial=json.loads(save.read_bytes());tokens=[initial['players'][str(i)]['token'] for i in (1,2)]
 assert all('navigation' not in c for c in initial['creatures'])
 owner,observer=(Peer(address,t) for t in tokens);peers=[owner,observer];wait(peers,lambda:all(p.welcome for p in peers))
 drive(lambda:910 in creatures() and creatures()[910]['position'][2]<-2.8)
 first=pause_save();samples=[c for s in owner.snapshots for c in s['creatures']]
 peaks={i:max(c['position'][1] for c in samples if c['id']==i) for i in (910,938,997)}
 assert peaks[910]>=66 and peaks[938]<65.01 and peaks[997]<65.01,peaks
 saved={c['view']['id']:c for c in first['creatures']};assert saved[938]['view']['position'][2]>-.8 and saved[997]['view']['position'][2]>-.1
 assert all(c['view']['health']==1 for c in first['creatures']) and all(p.you['health']==1 for p in peers)
 for c in first['creatures']:
  assert set(c['navigation']) <= {'pilot_random','motion_random','rotation','behavior','voice'}
  assert set(c['navigation']['behavior']) == {'walk_random','look_random','path_random','model_random'}
 left={s['tick']:s['creatures'] for s in owner.snapshots};right={s['tick']:s['creatures'] for s in observer.snapshots};common=left.keys()&right.keys();assert len(common)>40 and all(left[t]==right[t] for t in common)
 assert owner.material_sounds and observer.material_sounds
 for peer in peers:peer.close()
 peers=[];proc.wait(timeout=20);assert proc.returncode==0;log.close()
 proc,log,address=start('after-restart',240)
 owner,observer=(Peer(address,t) for t in tokens);peers=[owner,observer];wait(peers,lambda:all(p.welcome for p in peers))
 restored=pause_save();assert restored['elapsed']==first['elapsed']
 for old,new in zip(first['creatures'],restored['creatures']):assert old['navigation']==new['navigation'] and old['body']==new['body']
 age=restored['elapsed'];drive(lambda:owner.view['elapsed']>=age+1.)
 final=pause_save()
 for old,new in zip(restored['creatures'],final['creatures']):
  assert old['navigation']['motion_random']!=new['navigation']['motion_random']
  assert 3.4<=new['body']['profile']['walk']<=4 and new['view']['health']==1
 r=dict(protocol=VERSION,real_production_server_processes=2,independent_tcp_clients=2,initialization_before_runtime=True,post_transfer_state_injection=False,only_ordinary_input_and_save=True,autonomous_server_one_metre_jump=True,peaks_feet_y=peaks,two_metre_wall_and_cactus_not_crossed=True,matching_snapshot_ticks=len(common),both_peers_identical_creature_views=True,body_quaternion_and_rng_preserved_by_actual_restart=True,paused_reload_does_not_advance_world=True,source_locomotion_load_draws_fresh_speed_factors_on_resume=True,source_pilot_and_autojump_transients_not_saved=True,actual_authoritative_footstep_events=True,players_and_animals_uninjured=True,high_level_target_generator_still_legacy=False,complete_animal_ai_or_public_security=False)
 Path('validation/behavior-navigation-server-probe.json').write_text(json.dumps(r,indent=2)+'\n',encoding='utf8');print(json.dumps(r,indent=2))
finally:
 for peer in peers:
  try:peer.close()
  except OSError:pass
 try:proc.wait(timeout=22)
 except subprocess.TimeoutExpired:proc.terminate();proc.wait(timeout=5)
 log.close()
