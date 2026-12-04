"""Independent ordinary-input TCP chest storage, contention, physical collection and restart."""
import argparse,json,math,os,re,shutil,socket,subprocess,time
from pathlib import Path
from server_probe_client import Peer,wait
from protocol_version import SAVE_VERSION, VERSION
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,required=True);p.add_argument('--save-dir',type=Path,required=True);p.add_argument('--older-binary',type=Path);a=p.parse_args()
binary=a.binary.resolve();directory=a.save_dir.resolve();directory.mkdir(parents=True,exist_ok=True)
course=directory/'survival-chest-course-42.server.json';flat=directory/'survival-flat-42.server.json';assert not course.exists() and not flat.exists(),'Use a fresh private save directory'
env=os.environ.copy();rustup=shutil.which('rustup') or str(Path.home()/'.cargo/bin/rustup.exe');rust_bin=Path(subprocess.check_output([rustup,'which','rustc'],cwd=ROOT,text=True).strip()).parent;env['PATH']=os.pathsep.join([str(binary.parent/'deps'),str(rust_bin),env['PATH']])
peers=[];server=None;log=None;point=[0,65,1]
def start(course_mode,ticks):
 global server,log
 path=directory/('before.log' if course_mode else 'after.log');log=path.open('w',encoding='utf8')
 flags=['--chest-course'] if course_mode else ['--flat','--seed','42']
 server=subprocess.Popen([str(binary),'--server','127.0.0.1:0','--server-ticks',str(ticks),'--save-dir',str(directory),*flags],cwd=ROOT,env=env,stdout=log,stderr=subprocess.STDOUT,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
 deadline=time.monotonic()+12
 while time.monotonic()<deadline:
  text=path.read_text(encoding='utf8');assert server.poll() is None,text;m=re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)',text)
  if m:return ('127.0.0.1',int(m[1]))
  time.sleep(.025)
 raise AssertionError('Chest server startup timeout')
def stop():
 global peers
 for peer in peers:peer.close()
 peers=[];assert server.wait(timeout=45)==0;log.close()
def command(peer,intent,accepted=True):
 seq=peer.command(intent);wait(peers,lambda:seq in peer.results and peer.you['acknowledged']>=seq);assert peer.results[seq] is accepted,(intent,peer.results.get(seq));return seq
def input_value(peer,active=False,use=False,dig=False,selected=0,horizontal=False,axes=(0,0,0)):
 dx,dy,dz=[point[i]+.5-peer.position[i] for i in range(3)];yaw=math.atan2(-dx,-dz);pitch=0 if horizontal else math.atan2(dy,math.hypot(dx,dz))
 chunk=peer.chunks.get((point[0]//16,point[2]//16));target=dict(cell=point,value=45,revision=chunk['revision']) if chunk else None
 return {'Input':dict(target=target,axes=list(axes),yaw=yaw,pitch=pitch,jump=False,toggle_flight=False,toggle_crouch=False,dig=dig,use_item=use,selected=selected,active=active)}
def open_chest(peer):
 command(peer,input_value(peer));wait(peers,lambda:(0,0) in peer.chunks);command(peer,input_value(peer,True,True));wait(peers,lambda:peer.view.get('chest') is not None)
def slot(peer,index,chest=None):
 chest=chest or peer.view.get('chest');raw=peer.you['inventory']['slots'][index] if index<26 else chest['chest']['slots'][index-26];return raw if raw['count'] else dict(value=0,count=0)
def transfer(peer,source,target,single=False,split=False,chest=None):
 chest=chest or peer.view['chest'];return {'ContainerMove':{'bench':chest['target'],'from':source,'to':target,'source':slot(peer,source,chest),'target':slot(peer,target,chest),'single':single,'split':split}}
def pause_save(path):
 for peer in peers:command(peer,input_value(peer))
 owner.saved=False;command(owner,'Save');wait(peers,lambda:owner.saved);return json.loads(path.read_bytes())
def stored_slots(s):return [x if x['count'] else dict(value=0,count=0) for x in s]
try:
 address=start(True,600);initial=json.loads(course.read_bytes());owner=Peer(address,initial['players'][str(initial['local_owner'])]['token']);peers=[owner];wait(peers,lambda:owner.welcome is not None)
 observer=Peer(address);peers.append(observer);wait(peers,lambda:observer.welcome is not None)
 open_chest(owner);open_chest(observer)
 put=transfer(owner,0,26);command(owner,put);command(owner,put,False);wait(peers,lambda:slot(observer,26)['count']==5)
 ra,rb=transfer(owner,26,0),transfer(observer,26,0);assert ra==rb and ra['ContainerMove']['source']['count']==5;sa=owner.command(ra);sb=observer.command(rb);wait(peers,lambda:sa in owner.results and sb in observer.results)
 assert owner.results[sa]!=observer.results[sb]
 winner=owner if owner.results[sa] else observer;wait(peers,lambda:slot(winner,0)['count']==5 and slot(winner,26)['count']==0)
 command(winner,transfer(winner,0,26));wait(peers,lambda:slot(owner,26)['count']==5 and slot(observer,26)['count']==5)
 command(owner,transfer(owner,26,27,True,True));wait(peers,lambda:slot(owner,26)['count']==4 and slot(observer,27)['count']==1)
 # Walk away through ordinary input, keeping the shared panel reference; writes must fail.
 def distance():return math.dist(owner.position,[x+.5 for x in point])
 for axis,predicate in [(1,lambda:distance()>6.3),(-1,lambda:distance()<3.5)]:
  deadline=time.monotonic()+5
  while not predicate():
   assert time.monotonic()<deadline;owner.command(input_value(owner,True,axes=(0,0,axis)));owner.read();observer.read();time.sleep(.02)
  command(owner,input_value(owner))
  if axis==1:command(owner,transfer(owner,26,0),False)
 cached=owner.view['chest'];command(owner,'CloseCrafting');wait(peers,lambda:owner.view.get('chest') is None);command(owner,transfer(owner,26,0,chest=cached),False);open_chest(owner)
 saved=pause_save(course);assert saved['version']==SAVE_VERSION;assert stored_slots(saved['chests'][0][1]['slots'])==stored_slots(owner.view['chest']['chest']['slots'])
 left={s['tick']:s['chest'] for s in owner.snapshots if s.get('chest')};right={s['tick']:s['chest'] for s in observer.snapshots if s.get('chest')};common=left.keys()&right.keys();assert len(common)>=3 and all(left[t]==right[t] for t in common)
 tokens=[p.welcome['token'] for p in peers];stop();shutil.copyfile(course,flat)
 address=start(False,900);owner,observer=[Peer(address,t) for t in tokens];peers=[owner,observer];wait(peers,lambda:all(p.welcome for p in peers));open_chest(owner);open_chest(observer)
 assert slot(owner,26)['count']==4 and slot(owner,27)['count']==1;identity=owner.view['chest']['target']['identity']
 command(owner,transfer(owner,26,0));wait(peers,lambda:slot(owner,0)['count']==4 and slot(observer,26)['count']==0)
 command(owner,'CloseCrafting');wait(peers,lambda:owner.view.get('chest') is None);command(owner,input_value(owner,True,horizontal=True));command(owner,{'Drop':{'slot':0,'expected':slot(owner,0)}})
 start_tick=owner.tick;deadline=time.monotonic()+5
 while owner.tick<start_tick+24:
  assert time.monotonic()<deadline;owner.command(input_value(owner,True,horizontal=True));wait(peers,lambda:owner.tick>start_tick);owner.read();observer.read();time.sleep(.03)
 open_chest(owner);wait(peers,lambda:slot(owner,26)['count']==0 and slot(owner,27)['count']==5 and slot(observer,27)['count']==5);assert slot(owner,0)['count']==0
 assert any(e.get('Sound',{}).get('directory')=='Audio/PickableCollected' for e in owner.effects)
 # The real axe and ordinary dig input remove the chest; remaining contents become pickables.
 command(owner,'CloseCrafting');wait(peers,lambda:owner.view.get('chest') is None)
 deadline=time.monotonic()+9
 while observer.view.get('chest') is not None:
  assert time.monotonic()<deadline,'Normal axe dig failed';owner.command(input_value(owner,True,dig=True,selected=6));owner.read();observer.read();time.sleep(.025)
 command(owner,input_value(owner));wait(peers,lambda:owner.view.get('chest') is None)
 stored=pause_save(flat);assert not stored.get('chests');items=[x for x in stored['pickables']['items'] if x['value']==9 and not x['removed']];assert sum(x['count'] for x in items)==5
 assert owner.you['inventory']['slots'][6]['value']!=37,'Axe wear missing'
 stop()
 older_rejected=None
 if a.older_binary:
  # A separate private copy with a live chest proves older readers refuse version 3.
  check=directory/'old-reader';check.mkdir();probe=check/'survival-flat-42.server.json';shutil.copyfile(course,probe);before=probe.read_bytes()
  result=subprocess.run([str(a.older_binary.resolve()),'--server','127.0.0.1:0','--flat','--seed','42','--server-ticks','1','--save-dir',str(check)],cwd=ROOT,env=env,capture_output=True,timeout=12)
  assert result.returncode!=0 and probe.read_bytes()==before;older_rejected=True
 report=dict(protocol=VERSION,real_server_processes=2,TCP_peers=2,initialization_before_runtime=True,post_transfer_simulation_injection=False,normal_input_opens_chest=True,shared_ticks_matched=len(common),shared_stack_won_once=True,stale_and_closed_requests_rejected=True,out_of_reach_normal_walk_rejected=True,identical_observed_race_requests=True,split=True,restart_preserves_slots_identity=True,identity=identity,Q_throw_collected_by_chest=True,matching_existing_stack_before_empty_slot=True,normal_axe_demolition_drops_five_wood_once=True,axe_wear=True,older_reader_refuses_chest_without_writing=older_rejected)
 (ROOT/'validation/chest-server-probe.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
finally:
 for peer in peers:
  try:peer.close()
  except OSError:pass
 if server and server.poll() is None:server.terminate();server.wait(timeout=10)
 if log and not log.closed:log.close()
