"""Independent production processes; declared offline scene, then ordinary TCP intents only."""
import argparse,hashlib,json,math,os,re,subprocess,time
from pathlib import Path
from server_probe_client import Peer,wait
from protocol_version import VERSION
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,required=True);p.add_argument('--save-dir',type=Path,required=True);p.add_argument('--mode',choices=['Survival','Creative'],default='Survival');a=p.parse_args()
binary=a.binary.resolve();directory=a.save_dir.resolve();assert directory.is_relative_to(ROOT/'target') and not directory.exists()
env=os.environ.copy();rustc=Path(subprocess.check_output(['rustup','which','rustc'],text=True).strip());env['PATH']=os.pathsep.join([str(binary.parent/'deps'),str(rustc.parent),env.get('PATH','')]);flags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0
peers=[];proc=log=None;ack_waits=[]
# Bootstrap the normal private electric course and wait for its process to exit.
directory.parent.mkdir(parents=True,exist_ok=True)
bootstrap=directory.parent/(directory.name+'-bootstrap.log')
with bootstrap.open('w',encoding='utf8') as f:
 subprocess.run([str(binary),'--server','127.0.0.1:0','--server-ticks','1','--electricity-course','--mode',a.mode,'--save-dir',str(directory)],cwd=ROOT,env=env,stdout=f,stderr=subprocess.STDOUT,creationflags=flags,check=True,timeout=30)
save=next(directory.glob('*.server.json'));initial=json.loads(save.read_bytes());initial['calendar']['mode']=2
owner_key=min(initial['players'],key=int);actor=initial['players'][owner_key];owner_token=actor['token']
actor['sleep']={'start':None,'manual':False}  # Pair the course's declared fatigue with a complete awake state.
actor['view']['inventory']['slots'][6]={'value':31,'count':9999 if a.mode=='Creative' else 16}
save.write_text(json.dumps(initial,separators=(',',':')),encoding='utf8')
declared_sha=hashlib.sha256(save.read_bytes()).hexdigest()
def start(stage):
 path=directory.parent/(directory.name+'-'+stage+'.log');stream=path.open('w',encoding='utf8')
 process=subprocess.Popen([str(binary),'--server','127.0.0.1:0','--server-ticks','750','--load-save',str(save),'--save-dir',str(directory)],cwd=ROOT,env=env,stdout=stream,stderr=subprocess.STDOUT,creationflags=flags)
 deadline=time.monotonic()+25
 while time.monotonic()<deadline:
  text=path.read_text(encoding='utf8');assert process.poll() is None,text
  m=re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)',text)
  if m:return process,stream,('127.0.0.1',int(m[1]))
  time.sleep(.025)
 process.terminate();stream.close();raise AssertionError('lighting startup timeout')
def attach(addr,tokens):
 global peers,owner,observer
 owner,observer=[Peer(addr,t) for t in tokens];peers=[owner,observer];wait(peers,lambda:all(p.welcome for p in peers))
 for peer in peers:peer.input(active=False)
 wait(peers,lambda:all((0,0) in p.lights for p in peers),timeout=15)
def value(peer,cell):
 k=(cell[0]//16,cell[2]//16);c=peer.chunks.get(k)
 if c is None:return None
 i=cell[1]+256*((cell[0]&15)+16*(cell[2]&15));at=0
 for n,v in c['runs']:
  if i<at+n:return dict(cell=cell,value=v,revision=c['revision'])
  at+=n
 raise AssertionError('terrain RLE')
def light(peer,cell):
 c=peer.lights.get((cell[0]//16,cell[2]//16))
 if c is None:return None
 i=cell[1]+256*((cell[0]&15)+16*(cell[2]&15));at=0
 for n,v in c['runs']:
  if i<at+n:return v
  at+=n
 raise AssertionError('light RLE')
def request(cell,slot=0,use=False,dig=False,active=True):
 d=[cell[0]+.5-owner.position[0],cell[1]+(.9999 if cell[1]==64 else .1)-owner.position[1],cell[2]+.5-owner.position[2]];length=math.sqrt(sum(x*x for x in d))
 return owner.command({'Input':dict(target=value(owner,cell),axes=[0,0,0],yaw=math.atan2(-d[0],-d[2]),pitch=math.asin(d[1]/length),jump=False,toggle_flight=False,toggle_crouch=False,dig=dig,use_item=use,selected=slot,active=active)})
def drive(done,cell,slot=0,use=False,dig=False):
 deadline=time.monotonic()+12
 while time.monotonic()<deadline:
  observer.input(active=False)  # Normal idle input/keepalive, as the real client sends.
  started=time.monotonic();seq=request(cell,slot,use,dig);wait(peers,lambda:seq in owner.results);ack_waits.append(time.monotonic()-started);assert owner.results[seq],owner.result_reasons[seq]
  if done():return
  time.sleep(.04)
 raise AssertionError(('lighting action timeout',cell,slot,use,dig,[light(p,[1,65,2]) for p in peers]))
def save_world():
 for peer in peers:
  seq=peer.input(active=False);wait(peers,lambda:peer.results.get(seq)is True)
 owner.saved=False;seq=owner.command('Save');wait(peers,lambda:owner.saved and owner.results.get(seq)is True)
 return json.loads(save.read_bytes())
def stop():
 global peers
 for peer in peers:peer.close()
 peers=[];proc.wait(timeout=35);assert proc.returncode==0;log.close()
try:
 proc,log,addr=start('initial');attach(addr,[owner_token,None]);tokens=[p.welcome['token'] for p in peers]
 assert owner.view['environment']['moon']==4 and owner.view['environment']['sky']==0
 assert all(light(p,[1,65,2])==0 for p in peers)
 before=owner.you['inventory']['slots'][6]['count']
 drive(lambda:value(owner,[0,65,2])['value']&1023==31,[0,64,2],6,True)
 drive(lambda:all(light(p,[1,65,2])==14 for p in peers),[0,65,2],6)
 assert owner.you['inventory']['slots'][6]['count']==(before-1 if a.mode=='Survival' else 9999)
 saved=save_world();assert 'lighting' not in saved
 stop();proc,log,addr=start('restart');attach(addr,tokens)
 wait(peers,lambda:all(light(p,[1,65,2])==14 for p in peers),timeout=15)
 drive(lambda:value(owner,[0,65,2])['value']&1023==0,[0,65,2],5,dig=True)
 drive(lambda:all(light(p,[1,65,2])==0 for p in peers),[0,64,2],5)
 after_action=owner.view['game_time']+.4
 drive(lambda:owner.view['game_time']>=after_action,[0,65,0])
 seq=request([0,65,0],use=True);wait(peers,lambda:owner.results.get(seq)is True)
 drive(lambda:all(light(p,[3,66,0])==14 for p in peers),[0,65,0])
 after_action=owner.view['game_time']+.4
 drive(lambda:owner.view['game_time']>=after_action,[0,65,0])
 seq=request([0,65,0],use=True);wait(peers,lambda:owner.results.get(seq)is True)
 drive(lambda:all(light(p,[3,66,0])==0 for p in peers),[0,65,0])
 final=save_world();stop()
 report=dict(mode=a.mode,protocol=VERSION,save_version=final['version'],binary_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),declared_offline_scene_sha256=declared_sha,bootstrap_processes=1,gameplay_server_processes=2,independent_tcp_clients=2,torch_placed_then_restarted_then_dug=True,dynamic_switch_bulb_on_off=True,both_replicas_neighbor_14_then_0=True,derived_light_not_saved=True,post_runtime_state_injection=False,maximum_observed_command_ack_seconds=max(ack_waits))
 (ROOT/'validation'/('lighting-server-'+a.mode+'.json')).write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report))
finally:
 for peer in peers:
  try:peer.close()
  except OSError:pass
 if proc and proc.poll() is None:proc.terminate();proc.wait(timeout=10)
 if log and not log.closed:log.close()
