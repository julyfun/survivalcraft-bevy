"""Independent production processes: logical store world drops, shared race, normal reach and exact restart."""
import argparse,hashlib,json,math,os,re,subprocess,time
from pathlib import Path
from server_probe_client import Peer,wait
from protocol_version import VERSION
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,required=True);p.add_argument('--save-dir',type=Path,required=True);a=p.parse_args()
binary=a.binary.resolve();directory=a.save_dir.resolve();directory.mkdir(parents=True,exist_ok=True);env=os.environ.copy();rustc=subprocess.check_output(['rustup','which','rustc'],text=True).strip();env['PATH']=str(binary.parent/'deps')+os.pathsep+str(Path(rustc).parent)+os.pathsep+env.get('PATH','')
peers=[];processes=[];logs=[];reports=[];point=[0,65,-3]
def start(args,label,reload=False):
 path=directory/f'{label}.log';log=path.open('w',encoding='utf8');logs.append(log)
 proc=subprocess.Popen([str(binary),'--server','127.0.0.1:0','--server-ticks',str(120 if reload else 300),*args],cwd=ROOT,env=env,stdout=log,stderr=subprocess.STDOUT,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0);processes.append(proc)
 deadline=time.monotonic()+15
 while time.monotonic()<deadline:
  text=path.read_text(encoding='utf8');assert proc.poll() is None,text;m=re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)',text)
  if m:return proc,('127.0.0.1',int(m[1]))
  time.sleep(.02)
 raise AssertionError('World drop server startup timeout')
def command(peer,intent,accepted=True):
 seq=peer.command(intent);wait(peers,lambda:seq in peer.results and peer.you['acknowledged']>=seq);assert peer.results[seq] is accepted,(kind,intent,peer.results.get(seq));return seq
def input_value(peer,active=False,use=False,axes=(0,0,0)):
 dx,dy,dz=[point[i]+.5-peer.position[i] for i in range(3)];yaw=math.atan2(-dx,-dz);pitch=math.atan2(dy,math.hypot(dx,dz));chunk=peer.chunks.get((0,-1))
 target=dict(cell=point,value={'table':27,'furnace':64,'chest':45}.get(kind,0),revision=chunk['revision']) if chunk and kind in ['table','furnace','chest'] else None
 return {'Input':dict(target=target,axes=list(axes),yaw=yaw,pitch=pitch,jump=False,toggle_flight=False,toggle_crouch=False,dig=False,use_item=use,selected=0,active=active)}
def open_container(peer):
 command(peer,input_value(peer));wait(peers,lambda:(0,-1) in peer.chunks);command(peer,input_value(peer,True,True));wait(peers,lambda:peer.view.get({'table':'workbench','furnace':'furnace','chest':'chest'}[kind]) is not None)
def close(proc):
 for peer in peers:peer.close()
 peers.clear();assert proc.wait(timeout=18)==0
def connect(address,tokens):
 peers.extend(Peer(address,t) for t in tokens);wait(peers,lambda:all(x.welcome for x in peers))
 for peer in peers:command(peer,input_value(peer))
 return peers
def save_now(owner,path):
 owner.saved=False;command(owner,'Save');wait(peers,lambda:owner.saved);return json.loads(path.read_bytes())
def canonical(value):
 # Empty slot raw values are reset by original sparse save/load semantics.
 if isinstance(value,dict):
  if set(value)=={'value','count'} and not value['count']:return dict(value=0,count=0)
  return {k:canonical(v) for k,v in value.items()}
 if isinstance(value,list):return [canonical(x) for x in value]
 return value
try:
 for kind in ['bag','creative','personal','clothing','table','furnace','chest']:
  private=directory/kind;private.mkdir();mode='creative' if kind=='creative' else 'survival';save=private/f'{mode}-world-drop-{kind}-42.server.json'
  proc,address=start(['--world-drop-course',kind,'--save-dir',str(private)],kind)
  initial=json.loads(save.read_bytes());owner_id=str(initial['local_owner']);observer_id=next(x for x in initial['players'] if x!=owner_id);tokens=[initial['players'][i]['token'] for i in [owner_id,observer_id]];rng=initial['pickables']['random']
  owner,observer=connect(address,tokens);shared=kind in ['table','furnace','chest']
  if shared:
   for peer in peers:open_container(peer)
   for peer in peers:command(peer,input_value(peer))
  if kind in ['bag','creative']:inventory='Creative' if kind=='creative' else 'Bag';slot=0;expected=owner.you['inventory']['slots'][0]
  elif kind=='personal':inventory='PersonalCrafting';slot=4;expected=owner.you['personal_crafting']['slots'][4]
  elif kind=='clothing':inventory='Clothing';slot=1;expected=dict(value=owner.you['clothes']['layers'][1][-1],count=1)
  else:
   key={'table':'workbench','furnace':'furnace','chest':'chest'}[kind];view=owner.view[key];inventory=dict(Container=view['target']);slot={'table':9,'furnace':3,'chest':0}[kind];expected=view[{'table':'table','furnace':'furnace','chest':'chest'}[kind]]['slots'][slot]
  def payload(single=False,direction=(0,0,-1),expected=expected,slot=slot,inventory=inventory):return {'WorldDrop':dict(inventory=inventory,slot=slot,expected=expected,single=single,direction=list(direction))}
  for direction in [(0,0,0),(0,0,-2)]:command(owner,payload(direction=direction),False)
  command(owner,payload(expected=dict(expected,count=expected['count']+1)),False);command(owner,payload(slot=65535),False)
  if shared:command(owner,payload(inventory=dict(Container=dict(view['target'],identity=view['target']['identity']+1))),False)
  if kind=='chest':
   # Reach test changes the actual body through normal movement, then returns.
   def distance():return math.dist(owner.position,[x+.5 for x in point])
   for axis,predicate in [(1,lambda:distance()>6.4),(-1,lambda:distance()<4.0)]:
    deadline=time.monotonic()+4
    while not predicate():
     assert time.monotonic()<deadline,'Normal reach route timeout';owner.command(input_value(owner,True,axes=(0,0,axis)));owner.read();observer.read();time.sleep(.02)
    command(owner,input_value(owner))
    if axis==1:command(owner,payload(),False)
   open_container(owner)
   for peer in peers:command(peer,input_value(peer))
  if kind in ['personal','table']:command(owner,payload(single=True),False)
  positions=[x.position[:] for x in peers]
  if kind=='chest':
   left,right=owner.command(payload()),observer.command(payload());wait(peers,lambda:left in owner.results and right in observer.results);assert owner.results[left]!=observer.results[right];winner=0 if owner.results[left] else 1
  else:command(owner,payload());winner=0
  wait(peers,lambda:len(owner.view['pickables'])==len(observer.view['pickables'])==1)
  item=owner.view['pickables'][0];count=20 if kind in ['personal','table'] else 1 if kind in ['creative','clothing'] else expected['count']
  assert item['position']==positions[winner] and item['velocity']==[0.,0.,-12.] and item['value']==expected['value'] and item['count']==count,(kind,item,positions)
  command(owner,payload(),False);saved=save_now(owner,save);assert saved['pickables']['items']==[item] and saved['pickables']['random']==rng
  before=saved['players'][owner_id]['view'];close(proc)
  proc,address=start(['--load-save',str(save)],kind+'-reload',True);owner,observer=connect(address,tokens)
  assert canonical(owner.you['inventory']['slots'])==canonical(before['inventory']['slots']) and canonical(owner.you['personal_crafting']['slots'])==canonical(before['personal_crafting']['slots']) and owner.you['clothes']==before['clothes']
  reloaded=save_now(owner,save);assert reloaded['pickables']['items']==[item] and reloaded['pickables']['random']==rng
  for key in ['tables','furnaces','chests']:assert canonical(reloaded.get(key))==canonical(saved.get(key))
  close(proc);reports.append(dict(inventory=kind,TCP_peers=2,normal_use_opens_container=shared,source_count=count,server_owned_origin_and_speed_12=True,invalid_direction_count_index_and_stale_requests_rejected=True,source_result_batch=kind in ['personal','table'],identical_shared_race_once=kind=='chest',normal_walk_out_of_reach_rejected=kind=='chest',exact_file_restart_and_credentials=True,pickable_rng_unchanged=True))
  print(f'Verified production world drop: {kind}',flush=True)
 result=dict(protocol=VERSION,binary_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),real_server_processes=len(processes),cases=reports,post_runtime_core_inventory_pose_injection=False)
 (ROOT/'validation/world-drop-server-probe.json').write_text(json.dumps(result,indent=2)+'\n',encoding='utf8');print(json.dumps(result,indent=2))
finally:
 for peer in peers:
  try:peer.close()
  except OSError:pass
 for proc in processes:
  if proc.poll() is None:proc.wait(timeout=18)
 for log in logs:log.close()
