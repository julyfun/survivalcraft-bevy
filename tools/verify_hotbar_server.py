"""Real production TCP processes: legacy toolbar adoption, invalid requests, exact save reload."""
import argparse,hashlib,json,os,re,shutil,subprocess,time
from pathlib import Path
from server_probe_client import Peer,wait
from protocol_version import SAVE_VERSION, VERSION
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,required=True);p.add_argument('--save-dir',type=Path,required=True);p.add_argument('--ordinary-save',type=Path);a=p.parse_args()
binary=a.binary.resolve();directory=a.save_dir.resolve();directory.mkdir(parents=True,exist_ok=True)
env=os.environ.copy();rustc=subprocess.check_output(['rustup','which','rustc'],text=True).strip();env['PATH']=str(binary.parent/'deps')+os.pathsep+str(Path(rustc).parent)+os.pathsep+env.get('PATH','')
peers=[];processes=[];logs=[];reports=[]
def start(args,label):
 path=directory/f'{label}.log';log=path.open('w',encoding='utf8');logs.append(log)
 proc=subprocess.Popen([str(binary),'--server','127.0.0.1:0','--server-ticks','300',*args],stdout=log,stderr=subprocess.STDOUT,env=env,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0);processes.append(proc)
 deadline=time.monotonic()+18
 while time.monotonic()<deadline:
  text=path.read_text(encoding='utf8');assert proc.poll() is None,text;m=re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)',text)
  if m:return proc,('127.0.0.1',int(m[1]))
  time.sleep(.02)
 raise AssertionError('Production toolbar server startup timeout')
def command(peer,intent,accepted=True):
 seq=peer.command(intent);wait(peers,lambda:seq in peer.results and peer.you['acknowledged']>=seq);assert peer.results[seq] is accepted,(intent,peer.results.get(seq));return seq
def idle(peer,selected=9):
 command(peer,{'Input':dict(target=None,axes=[0,0,0],yaw=.7,pitch=0,jump=False,toggle_flight=False,toggle_crouch=False,dig=False,use_item=False,selected=selected,active=False)})
def connect(address,token):
 owner,observer=Peer(address,token),Peer(address);peers.extend([owner,observer]);wait(peers,lambda:all(x.welcome for x in peers))
 for x in peers:idle(x)
 return owner,observer
def save_now(owner,path):
 owner.saved=False;command(owner,'Save');wait(peers,lambda:owner.saved);return json.loads(path.read_bytes())
def close(proc):
 for x in peers:x.close()
 peers.clear();assert proc.wait(timeout=18)==0
def total(slots):
 out={}
 for s in slots:
  if s['count']:out[s['value']]=out.get(s['value'],0)+s['count']
 return out
try:
 for creative in [False,True]:
  label='creative' if creative else 'survival';private=directory/label;private.mkdir();save=private/f'{label}-hotbar-course-42.server.json'
  proc,address=start(['--hotbar-course','--save-dir',str(private)]+(['--creative'] if creative else []),label)
  initial=json.loads(save.read_bytes());id=str(initial['local_owner']);token=initial['players'][id]['token'];assert initial['players'][id]['view']['inventory']['visible']==10
  rng=initial['pickables']['random'];owner,observer=connect(address,token)
  assert owner.you['inventory']['visible']==(10 if creative else 7)
  if creative:command(owner,{'HotbarSize':{'slots':7}})
  wait(peers,lambda:len(owner.view['pickables'])==len(observer.view['pickables'])==3)
  drops=owner.view['pickables'];assert [x['count'] for x in drops]==([1,1,1] if creative else [5,2,1])
  assert [x['value'] for x in drops]==[9,3|(1<<14),29]
  for x in drops:assert x['position']==[.5,65.5,.5] and abs(x['velocity'][0]+.64421767)<1e-7 and abs(x['velocity'][2]+.7648422)<1e-7
  assert owner.you['selected']==6
  for n in [7,7,10,9,7,0,11]:command(owner,{'HotbarSize':{'slots':n}},7<=n<=10 and (creative or n==7))
  command(owner,{'InventoryMove':{'from':0,'to':9,'source':owner.you['inventory']['slots'][0],'target':dict(value=0,count=0),'single':False,'split':False}},False)
  saved=save_now(owner,save);assert saved['pickables']['items']==drops and saved['pickables']['random']==rng
  assert saved['players'][id]['view']['inventory']['visible']==7;close(proc)
  proc,address=start(['--load-save',str(save)],label+'-reload');owner,observer=connect(address,token)
  assert owner.you['inventory']==saved['players'][id]['view']['inventory'] and owner.you['selected']==6
  again=save_now(owner,save);assert again['pickables']['items']==drops and again['pickables']['random']==rng;close(proc)
  reports.append(dict(mode=label,TCP_peers=2,legacy_10_slots_adopted=True,exact_source_drop_counts=[x['count'] for x in drops],invalid_and_hidden_target_requests_rejected=True,repeated_requests_and_reconnect_no_duplicate=True,pickable_rng_unchanged=True,exact_file_restart_and_credentials=True))
 ordinary=None
 if a.ordinary_save:
  original=a.ordinary_save.resolve();raw=original.read_bytes();before=json.loads(raw);private=directory/'ordinary';private.mkdir();copy=private/original.name;copy.write_bytes(raw)
  id=str(before['local_owner']);token=before['players'][id]['token'];proc,address=start(['--load-save',str(copy)],'ordinary-copy');owner,observer=connect(address,token)
  after=save_now(owner,copy);old=before['players'][id]['view']['inventory'];new=after['players'][id]['view']['inventory']
  assert after['elapsed']==before['elapsed'] and after['edits']==before['edits'] and after['version']==before['version']==SAVE_VERSION
  assert new['visible']==7 and new['slots'][:7]==old['slots'][:7] and new['slots'][10:]==old['slots'][10:]
  added=after['pickables']['items'][len(before['pickables']['items']):]
  assert total(old['slots'][7:10])==total(added) and after['pickables']['items'][:len(before['pickables']['items'])]==before['pickables']['items']
  assert after['pickables']['random']==before['pickables']['random'];close(proc)
  assert original.read_bytes()==raw
  ordinary=dict(original_sha256_unchanged=hashlib.sha256(raw).hexdigest(),private_copy_only=True,elapsed=before['elapsed'],edits=len(before['edits']),format_preserved=2,items_conserved=True,hidden_pickables_added=len(added),pickable_rng_unchanged=True)
 report=dict(protocol=VERSION,real_server_processes=len(processes),cases=reports,ordinary_world_copy=ordinary,post_runtime_core_or_inventory_injection=False)
 (ROOT/'validation/hotbar-server-probe.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
finally:
 for peer in peers:
  try:peer.close()
  except OSError:pass
 for proc in processes:
  if proc.poll() is None:proc.wait(timeout=18)
 for log in logs:log.close()
