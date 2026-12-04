"""Independent production processes: declared fresh scene, then ordinary TCP Input/Save only."""
import argparse,hashlib,json,math,os,re,subprocess,time
from pathlib import Path
from server_probe_client import Peer,wait
from protocol_version import SAVE_VERSION, VERSION
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,required=True);p.add_argument('--save-dir',type=Path,required=True);p.add_argument('--mode',choices=['Survival','Creative'],default='Survival');p.add_argument('--output',type=Path);a=p.parse_args()
binary=a.binary.resolve();directory=a.save_dir.resolve();assert directory.is_relative_to(ROOT/'target')and not directory.exists()
env=os.environ.copy();rustc=Path(subprocess.check_output(['rustup','which','rustc'],text=True).strip());env['PATH']=os.pathsep.join([str(binary.parent/'deps'),str(rustc.parent),env.get('PATH','')]);flags=subprocess.CREATE_NO_WINDOW if os.name=='nt'else 0
peers=[];proc=log=None;ack=[];ack_details=[];durable_saves=[];current_stage=None
directory.parent.mkdir(parents=True,exist_ok=True)
with (directory.parent/(directory.name+'-bootstrap.log')).open('w',encoding='utf8')as f:
 subprocess.run([str(binary),'--server','127.0.0.1:0','--server-ticks','1','--escape-course','--mode',a.mode,'--save-dir',str(directory)],cwd=ROOT,env=env,stdout=f,stderr=subprocess.STDOUT,creationflags=flags,check=True,timeout=40)
save=next(directory.glob('*.server.json'));initial=json.loads(save.read_bytes());assert len(initial['creatures'])==3;tokens=[v['token']for k,v in sorted(initial['players'].items(),key=lambda p:int(p[0]))];declared=hashlib.sha256(save.read_bytes()).hexdigest()
def start(stage):
 global current_stage
 current_stage=stage
 path=directory.parent/(directory.name+'-'+stage+'.log');stream=path.open('w',encoding='utf8')
 process=subprocess.Popen([str(binary),'--server','127.0.0.1:0','--server-ticks','750','--no-natural-spawns','--load-save',str(save),'--save-dir',str(directory)],cwd=ROOT,env=env,stdout=stream,stderr=subprocess.STDOUT,creationflags=flags)
 deadline=time.monotonic()+30
 while time.monotonic()<deadline:
  text=path.read_text(encoding='utf8');assert process.poll()is None,text
  m=re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)',text)
  if m:return process,stream,('127.0.0.1',int(m[1]))
  time.sleep(.025)
 process.terminate();stream.close();raise AssertionError('escape startup timeout')
def attach(addr):
 global peers
 peers=[Peer(addr,t)for t in tokens];wait(peers,lambda:all(p.welcome for p in peers))
 for p in peers:p.input(active=False)
 wait(peers,lambda:all((math.floor(p.position[0])//16,math.floor(p.position[2])//16)in p.lights for p in peers),timeout=18)
def command(peer,intent):
 start=time.monotonic();seq=peer.command(intent);wait(peers,lambda:seq in peer.results);latency=time.monotonic()-start;ack.append(latency);ack_details.append(dict(stage=current_stage,kind=intent if isinstance(intent,str)else next(iter(intent)),seconds=latency));assert peer.results[seq],peer.result_reasons[seq]
 return seq
def save_world():
 for p in peers:
  seq=p.input(active=False);wait(peers,lambda:seq in p.results);assert p.results[seq],p.result_reasons[seq]
 # Result means command acceptance, not durability. Observe the matching Saved
 # tick and persisted command revision before reporting a completed save.
 peer=peers[0];before=len(peer.saved_ticks);started=time.monotonic();seq=command(peer,'Save');stored=[None]
 def durable():
  if len(peer.saved_ticks)<=before or peer.you['acknowledged']<seq:return False
  value=json.loads(save.read_bytes())
  if value['players'][str(peer.you['id'])]['view']['acknowledged']<seq or value['tick']not in peer.saved_ticks[before:]:return False
  stored[0]=value;return True
 wait(peers,durable)
 durable_saves.append(dict(stage=current_stage,seconds=time.monotonic()-started,sequence=seq,tick=stored[0]['tick'],bytes=save.stat().st_size))
 return stored[0]
def drive(done):
 end=time.monotonic()+18
 while time.monotonic()<end:
  for i,p in enumerate(peers):
   started=time.monotonic();seq=p.input(active=i==0);wait(peers,lambda:seq in p.results);ack_details.append(dict(stage=current_stage,kind='IdleInput',seconds=time.monotonic()-started));assert p.results[seq],p.result_reasons[seq]
  if done():return
  time.sleep(.025)
 raise AssertionError(('escape drive timeout',peers[0].view))
def view(name):return next(c for c in peers[0].view['creatures']if c['model']==name)
def stop():
 global peers
 for p in peers:p.close()
 peers=[];proc.wait(timeout=35);assert proc.returncode==0;log.close()
try:
 proc,log,addr=start('initial');attach(addr);assert peers[0].view['game_time']==0
 def fish():return view('Bass_Freshwater')
 initial_positions={c['view']['id']:c['view']['position']for c in initial['creatures']}
 end=time.monotonic()+8
 while fish()['health']>=1.:
  assert time.monotonic()<end,('normal melee did not injure fish',peers[1].view)
  delta=[fish()['position'][i]+(.25 if i==1 else 0)-peers[1].position[i]for i in range(3)];length=math.sqrt(sum(v*v for v in delta))
  command(peers[1],{'Input':dict(target=None,axes=[0,0,0],yaw=math.atan2(-delta[0],-delta[2]),pitch=math.asin(delta[1]/length),jump=False,toggle_flight=False,toggle_crouch=False,dig=True,use_item=False,selected=0,active=True)})
  seq=peers[0].input(active=True);wait(peers,lambda:seq in peers[0].results);time.sleep(.01)
 seq=peers[1].input(active=False);wait(peers,lambda:seq in peers[1].results)
 drive(lambda:all(math.dist(c['position'],initial_positions[c['id']])>2. for c in peers[0].view['creatures']))
 assert all(any('Wings' in s['name']for s in p.material_sounds)for p in peers)
 before=save_world();assert before['version']==SAVE_VERSION
 assert [c['id']for c in peers[0].view['creatures']]==[c['id']for c in peers[1].view['creatures']]
 for c in before['creatures']:
  state=c['navigation']['fly_escape'if c['view']['model']=='Seagull'else'swim_escape'];assert set(state)=={'random'}
 stop();proc,log,addr=start('restart');attach(addr);after=save_world()
 assert after['elapsed']==before['elapsed']and after['next_creature']==before['next_creature']
 for b,c in zip(before['creatures'],after['creatures']):
  tag='fly_escape'if b['view']['model']=='Seagull'else'swim_escape';assert c['view']['id']==b['view']['id']and c['navigation'][tag]==b['navigation'][tag];assert c['body']['position']==b['body']['position']
 positions={c['view']['id']:c['view']['position']for c in after['creatures']}
 drive(lambda:all(math.dist(c['position'],positions[c['id']])>1. for c in peers[0].view['creatures']))
 final=save_world();assert all(c['view']['health']>0 for c in final['creatures']);stop()
 report=dict(mode=a.mode,protocol=VERSION,save_version=SAVE_VERSION,binary_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),declared_scene_sha256=declared,bootstrap_processes=1,gameplay_server_processes=2,independent_tcp_clients=2,normal_melee_fish_flees_and_bird_alarm_with_wings=True,two_replica_ids_identical=True,actual_restart_retains_component_random_ids_and_body_positions=True,only_random_serialized_for_escape_components=True,both_resume_autonomously=True,post_runtime_injection=False,maximum_observed_ack_seconds=max(ack),maximum_save_ack_seconds=max(v['seconds']for v in ack_details if v['kind']=='Save'),maximum_idle_input_ack_seconds=max(v['seconds']for v in ack_details if v['kind']=='IdleInput'),ack_observations=ack_details)
 report.update(save_ack_scope='Command acceptance only; durable observations additionally require Saved tick and persisted player acknowledgement.',maximum_durable_save_seconds=max(v['seconds']for v in durable_saves),durable_save_observations=durable_saves)
 output=a.output or ROOT/'validation'/('escape-server-'+a.mode+'.json');output.parent.mkdir(parents=True,exist_ok=True)
 output.write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report))
finally:
 for p in peers:
  try:p.close()
  except OSError:pass
 if proc and proc.poll()is None:proc.terminate();proc.wait(timeout=10)
 if log:log.close()
