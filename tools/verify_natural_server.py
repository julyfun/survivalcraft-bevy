"""Fresh production world and actual restart, two ordinary TCP clients, no live state injection."""
import argparse,hashlib,json,math,os,re,subprocess,time
from pathlib import Path
from server_probe_client import Peer,wait
from protocol_version import SAVE_VERSION, VERSION
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,required=True);p.add_argument('--save-dir',type=Path,required=True);p.add_argument('--mode',choices=['Survival','Creative'],default='Survival');p.add_argument('--terrain',choices=['Flat','Continent'],default='Flat');a=p.parse_args()
binary=a.binary.resolve();directory=a.save_dir.resolve();assert directory.is_relative_to(ROOT/'target') and not directory.exists()
env=os.environ.copy();rustc=Path(subprocess.check_output(['rustup','which','rustc'],text=True).strip());env['PATH']=os.pathsep.join([str(binary.parent/'deps'),str(rustc.parent),env.get('PATH','')]);flags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0
peers=[];proc=log=None;ack=[]
directory.parent.mkdir(parents=True,exist_ok=True)
bootstrap=directory.parent/(directory.name+'-bootstrap.log')
with bootstrap.open('w',encoding='utf8') as f:
 subprocess.run([str(binary),'--server','127.0.0.1:0','--server-ticks','1',*(['--flat']if a.terrain=='Flat'else[]),'--seed','42','--mode',a.mode,'--save-dir',str(directory)],cwd=ROOT,env=env,stdout=f,stderr=subprocess.STDOUT,creationflags=flags,check=True,timeout=30)
save=next(directory.glob('*.server.json'));initial=json.loads(save.read_bytes());assert not initial['creatures'] and not initial.get('natural')
initial['calendar']['mode']=1  # Explicit offline fixed-day context, before either gameplay server exists.
save.write_text(json.dumps(initial,separators=(',',':')),encoding='utf8');declared=hashlib.sha256(save.read_bytes()).hexdigest()
def start(stage):
 path=directory.parent/(directory.name+'-'+stage+'.log');stream=path.open('w',encoding='utf8')
 process=subprocess.Popen([str(binary),'--server','127.0.0.1:0','--server-ticks','750','--load-save',str(save),'--save-dir',str(directory)],cwd=ROOT,env=env,stdout=stream,stderr=subprocess.STDOUT,creationflags=flags)
 deadline=time.monotonic()+25
 while time.monotonic()<deadline:
  text=path.read_text(encoding='utf8');assert process.poll() is None,text
  m=re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)',text)
  if m:return process,stream,('127.0.0.1',int(m[1]))
  time.sleep(.025)
 process.terminate();stream.close();raise AssertionError('natural startup timeout')
def attach(addr,tokens):
 global peers
 peers=[Peer(addr,t)for t in tokens];wait(peers,lambda:all(p.welcome for p in peers))
 for p in peers:p.input(active=False)
 wait(peers,lambda:all((math.floor(p.position[0])//16,math.floor(p.position[2])//16)in p.lights for p in peers),timeout=15)
def command(peer,intent):
 started=time.monotonic();seq=peer.command(intent);wait(peers,lambda:seq in peer.results);ack.append(time.monotonic()-started);assert peer.results[seq],peer.result_reasons[seq]
def save_world():
 for p in peers:
  seq=p.input(active=False);wait(peers,lambda:seq in p.results);assert p.results[seq],p.result_reasons[seq]
 peers[0].saved=False;command(peers[0],'Save');wait(peers,lambda:peers[0].saved)
 return json.loads(save.read_bytes())
def stop():
 global peers
 for p in peers:p.close()
 peers=[];proc.wait(timeout=35);assert proc.returncode==0;log.close()
try:
 proc,log,addr=start('initial');attach(addr,[None,None]);tokens=[p.welcome['token']for p in peers]
 assert all(not p.view['creatures']and p.view['game_time']==0 for p in peers)
 end=time.monotonic()+30
 while peers[0].view['game_time']<7:
  assert time.monotonic()<end
  for i,p in enumerate(peers):
   seq=p.input(active=i==0);wait(peers,lambda:seq in p.results);assert p.results[seq],p.result_reasons[seq]
  time.sleep(.025)
 wait(peers,lambda:all(p.view['creatures']for p in peers))
 # Natural population was introduced in v11; flight, escape and moving-body
 # state legitimately select newer envelopes without changing its payload.
 before=save_world();assert before['version'] == SAVE_VERSION and before['natural']['chunks']
 ids=[c['view']['id']for c in before['creatures']];assert len(ids)==len(set(ids))and ids
 observed=set(c['id']for c in peers[0].view['creatures']);assert observed<=set(ids)
 assert observed==set(c['id']for c in peers[1].view['creatures'])
 stop();proc,log,addr=start('restart');attach(addr,tokens)
 after=save_world();assert after['natural']==before['natural'];assert after['next_creature']==before['next_creature'];assert after['elapsed']==before['elapsed']
 assert [c['view']['id']for c in after['creatures']]==ids
 assert all(set(c['id']for c in p.view['creatures'])==observed for p in peers)
 stop()
 report=dict(mode=a.mode,terrain=a.terrain,protocol=VERSION,save_version=before['version'],reloaded_save_version=after['version'],binary_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),declared_offline_scene_sha256=declared,bootstrap_processes=1,gameplay_server_processes=2,independent_tcp_clients=2,fresh_world_has_no_synthetic_residents=True,naturally_created=len(ids),replica_ids_identical=True,actual_restart_population_random_chunks_and_allocator_exact=True,paused_clock_exact=True,post_runtime_state_injection=False,maximum_observed_save_ack_seconds=max(ack))
 (ROOT/'validation'/('natural-server-'+a.mode+(''if a.terrain=='Flat'else'-Continent')+'.json')).write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report))
finally:
 for p in peers:
  try:p.close()
  except OSError:pass
 if proc and proc.poll()is None:proc.terminate();proc.wait(timeout=10)
 if log:log.close()
