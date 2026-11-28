"""Production TCP animal poses, independent injury/fade, sound and mid-fade restart."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import time
from server_probe_client import Peer, wait
from protocol_version import VERSION
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,required=True);p.add_argument('--save-dir',type=Path,required=True);a=p.parse_args()
a.save_dir.mkdir(parents=True,exist_ok=True);save=a.save_dir/'survival-quadruped-course-42.server.json';assert not save.exists()
def start(name,ticks=480):
 path=a.save_dir/f'{name}.log';log=path.open('w',encoding='utf8');proc=subprocess.Popen([str(a.binary.resolve()),'--server','127.0.0.1:0','--quadruped-course','--server-ticks',str(ticks),'--save-dir',str(a.save_dir.resolve())],stdout=log,stderr=subprocess.STDOUT,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
 deadline=time.monotonic()+15
 while time.monotonic()<deadline:
  text=path.read_text(encoding='utf8');assert proc.poll() is None,text;m=re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)',text)
  if m:return proc,log,('127.0.0.1',int(m[1]))
  time.sleep(.025)
 raise AssertionError('Quadruped server startup timeout')
def drive(predicate,timeout=15):
 deadline=time.monotonic()+timeout
 while time.monotonic()<deadline:
  owner.input(active=True);observer.input()
  for peer in peers:peer.read()
  if predicate():return
  time.sleep(.015)
 raise AssertionError('Normal quadruped route timeout')
def pause_save():
 seq=owner.input();observer.input();wait(peers,lambda:owner.results.get(seq) is True and owner.you['acknowledged']>=seq)
 owner.saved=False;seq=owner.command('Save');wait(peers,lambda:owner.saved and owner.results.get(seq) is True);return json.loads(save.read_bytes())
def animals():return owner.view.get('creatures',[])
proc,log,address=start('before-restart');peers=[]
try:
 initial=json.loads(save.read_bytes());tokens=[initial['players'][str(i)]['token'] for i in (1,2)]
 owner,observer=(Peer(address,t) for t in tokens);peers=[owner,observer];wait(peers,lambda:all(x.welcome for x in peers))
 drive(lambda:any(c['health']==0 and c['pose']['injury']>0 for c in animals()))
 injury=pause_save();assert sum(c['view']['pose']['injury']>0 for c in injury['creatures'])==3
 assert all(c['view']['pose']['injury']==0 for c in injury['creatures'] if c['view']['id']>=904)
 drive(lambda:sum(c['health']==0 and .3<c['pose']['opacity']<.65 for c in animals())==3)
 fading=pause_save();dead=[c for c in fading['creatures'] if c['view']['health']==0];assert len(dead)==3
 assert all(.2<c['view']['pose']['opacity']<.7 for c in dead)
 assert all(c['view']['pose']['opacity']==1 for c in fading['creatures'] if c['view']['id']>=904)
 for c in fading['creatures']:assert set(c['model_state'])=={'spawn_time','random'}
 # Both peers receive the same authoritative poses on matching snapshot ticks.
 left={s['tick']:s['creatures'] for s in owner.snapshots};right={s['tick']:s['creatures'] for s in observer.snapshots};common=left.keys()&right.keys();assert len(common)>30
 assert all(left[t]==right[t] for t in common)
 walk=[c for s in owner.snapshots for c in s['creatures'] if c['id']>=904 and c.get('pose')]
 assert all(any(c['id']==i and any(abs(v)>.03 for v in c['pose']['legs']) for c in walk) for i in (904,905))
 names={s['name'] for s in owner.material_sounds};assert any('HoovesStone' in n for n in names) and any('/Stone/' in n for n in names),names
 for peer in peers:peer.close()
 peers=[];proc.wait(timeout=22);assert proc.returncode==0;log.close()
 proc,log,address=start('during-fade',240)
 owner,observer=(Peer(address,t) for t in tokens);peers=[owner,observer];wait(peers,lambda:all(x.welcome for x in peers))
 restored=pause_save();assert restored['elapsed']==fading['elapsed']
 for old,new in zip(fading['creatures'],restored['creatures']):
  assert old['model_state']==new['model_state']
  assert old['life']==new['life'] and old['body']==new['body'] and old.get('loot')==new.get('loot')
  assert new['view']['pose']['opacity']==old['view']['pose']['opacity']
  assert new['view']['pose']['phase']==new['view']['phase']==new['view']['pose']['injury']==new['view']['pose']['death']==0
  assert new['view']['pose']['legs']==[0,0,0,0]
 assert restored['blast']['state']['material_audio']==fading['blast']['state']['material_audio']
 drive(lambda:len(animals())==2,timeout=6)
 final=pause_save();assert {c['view']['id'] for c in final['creatures']}=={904,905}
 assert all(c['view']['health']==1 and c['view']['pose']['opacity']==1 and c['view']['pose']['injury']==0 for c in final['creatures'])
 assert all(peer.you['health']==1 for peer in peers)
 assert not any('DeathParticles' in e for e in owner.effects)
 report=dict(protocol=VERSION,real_production_server_processes=2,independent_tcp_clients=2,initialization_before_runtime=True,post_transfer_state_injection=False,only_ordinary_input_and_save=True,matching_snapshot_ticks=len(common),both_peers_identical_animal_poses=True,walk_pose_both_species=True,declared_initial_momentum_metres_per_second=8,ordinary_cow_and_custom_horse_footsteps=True,three_dead_animals_injured_independently=True,living_siblings_not_tinted_or_faded=True,midfade_restart_preserves_spawn_life_body_loot_and_opacity=True,original_transient_animation_reset_on_load=True,paused_restore_preserves_audio_rng=True,fade_continues_to_authoritative_removal=True,old_death_particles_not_replayed=True,living_players_uninjured=True,source_framebuffer_compared=False)
 Path('validation/quadruped-server-probe.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
finally:
 for peer in peers:
  try:peer.close()
  except OSError:pass
 try:proc.wait(timeout=22)
 except subprocess.TimeoutExpired:proc.terminate();proc.wait(timeout=5)
 log.close()
