"""Ordinary production TCP mode rules, real fall, Adventure restoration and exact-file reload."""
import argparse,json,os,re,subprocess,time
from pathlib import Path
from server_probe_client import Peer,wait
from protocol_version import SAVE_VERSION, VERSION
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,required=True);p.add_argument('--save-dir',type=Path,required=True);p.add_argument('--older-binary',type=Path);a=p.parse_args()
binary=a.binary.resolve();directory=a.save_dir.resolve();directory.mkdir(parents=True,exist_ok=True)
env=os.environ.copy();rustc=subprocess.check_output(['rustup','which','rustc'],text=True).strip();env['PATH']=str(binary.parent/'deps')+os.pathsep+str(Path(rustc).parent)+os.pathsep+env.get('PATH','')
reports=[];processes=[];peers=[];logs=[]
def start(mode,load=False):
 path=directory/f'{mode}-{int(load)}.log';log=path.open('w',encoding='utf8');logs.append(log)
 args=['--load-save',str(save)] if load else ['--health-course','--mode',mode,'--world-name','Mode 42','--adventure-respawn','false','--friendly-fire','false','--save-dir',str(directory)]
 proc=subprocess.Popen([str(binary),'--server','127.0.0.1:0','--server-ticks','450',*args],env=env,stdout=log,stderr=subprocess.STDOUT,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0);processes.append(proc)
 deadline=time.monotonic()+12
 while time.monotonic()<deadline:
  text=path.read_text(encoding='utf8');assert proc.poll() is None,text;m=re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)',text)
  if m:return proc,('127.0.0.1',int(m[1]))
  time.sleep(.02)
 raise AssertionError('Modes server startup timed out')
def command(peer,intent,accepted=True):
 seq=peer.command(intent);wait(peers,lambda:seq in peer.results and peer.you['acknowledged']>=seq);assert peer.results[seq] is accepted,(intent,peer.results.get(seq));return seq
def drive(predicate,axes=(0,0,0),timeout=10):
 deadline=time.monotonic()+timeout
 while time.monotonic()<deadline:
  owner.input(axes=axes,active=True);observer.input()
  for peer in peers:peer.read()
  if predicate():return
  time.sleep(.02)
 raise AssertionError(('Modes ordinary route timeout',owner.you))
def pause_save():
 for peer in peers:
  seq=peer.input();wait(peers,lambda:peer.results.get(seq) is True)
 owner.saved=False;command(owner,'Save');wait(peers,lambda:owner.saved);return json.loads(save.read_bytes())
def close(proc):
 for peer in peers:peer.close()
 peers.clear();assert proc.wait(timeout=22)==0
try:
 for mode in ['Adventure','Cruel']:
  save=directory/f'{mode.lower()}-health-course-42.server.json';assert not save.exists(),'New private directory required'
  proc,address=start(mode);initial=json.loads(save.read_bytes());ids=[str(initial['local_owner'])]+[i for i in initial['players'] if i!=str(initial['local_owner'])];tokens=[initial['players'][i]['token'] for i in ids[:2]]
  owner,observer=Peer(address,tokens[0]),Peer(address,tokens[1]);peers=[owner,observer];wait(peers,lambda:all(p.welcome for p in peers))
  for peer in peers:
   seq=peer.input();wait(peers,lambda:peer.results.get(seq) is True and peer.you['acknowledged']>=seq)
  assert all(p.welcome['rules']['mode']==mode and not p.welcome['rules']['friendly_fire'] for p in peers)
  command(owner,'Respawn',False)
  slots=owner.you['inventory']['slots']
  command(owner,{'InventoryMove':{'from':10,'to':11,'source':slots[10],'target':slots[11],'single':False,'split':False}})
  command(owner,{'Drop':{'slot':0,'expected':owner.you['inventory']['slots'][0]}})
  drive(lambda:owner.you['health']==0,axes=(1,0,0));assert owner.you['life']['cause']=='Impact with the ground' and owner.you['level']==5
  drive(lambda:owner.you['life']['respawn_ready'])
  dead_tick=owner.tick;command(owner,'Respawn',mode!='Cruel')
  if mode=='Adventure':
   wait(peers,lambda:all(p.world_resets for p in peers) and owner.you['health']==1)
   assert owner.tick>=dead_tick and owner.you['level']==10
   assert owner.you['inventory']['slots'][0]['count']==7 and owner.you['inventory']['slots'][10]['count']==4 and owner.you['inventory']['slots'][11]['count']==0
   assert all(p.view['rules']['mode']==mode for p in peers)
  else:assert owner.you['health']==0 and not owner.world_resets
  saved=pause_save();assert saved['version']==SAVE_VERSION and saved['world_rules']['mode']==mode
  if mode=='Adventure':
   baseline=json.loads(save.with_suffix('.adventure-restart.json').read_bytes());assert saved['edits']==baseline['edits'] and saved['pickables']['items']==baseline['pickables']['items']
  before=owner.you.copy();close(proc)
  proc,address=start(mode,True);owner,observer=Peer(address,tokens[0]),Peer(address,tokens[1]);peers=[owner,observer];wait(peers,lambda:all(p.welcome for p in peers))
  for peer in peers:
   seq=peer.input();wait(peers,lambda:peer.results.get(seq) is True and peer.you['acknowledged']>=seq)
  assert all(p.welcome['rules']==saved['world_rules'] for p in peers) and owner.you['health']==before['health'] and owner.you['inventory']['slots']==before['inventory']['slots']
  assert owner.you['level']==before['level']
  if mode=='Cruel':command(owner,'Respawn',False)
  pause_save();close(proc)
  reports.append(dict(mode=mode,real_fall=True,ordinary_inventory_and_drop=True,death_action='immutable_snapshot_restore' if mode=='Adventure' else 'respawn_rejected',TCP_peers=2,exact_file_load_and_credentials=True,rules_and_inventory_persisted=True,format=4,simulation_injection_after_runtime=False))
 if a.older_binary:
  import shutil
  private=directory/'old-reader';private.mkdir();src=directory/'cruel-health-course-42.server.json';dest=private/'survival-flat-42.server.json';shutil.copyfile(src,dest);before=dest.read_bytes()
  oldenv=env.copy();oldenv['PATH']=str(a.older_binary.resolve().parent/'deps')+os.pathsep+oldenv['PATH']
  r=subprocess.run([str(a.older_binary.resolve()),'--server','127.0.0.1:0','--flat','--seed','42','--save-dir',str(private),'--server-ticks','1'],env=oldenv,capture_output=True,timeout=15);assert r.returncode!=0 and dest.read_bytes()==before and b'Server save settings/version mismatch' in r.stderr+r.stdout
 report=dict(protocol=VERSION,real_server_processes=len(processes),cases=reports,older_reader_refuses_without_writing=bool(a.older_binary),older_reader_error='Server save settings/version mismatch' if a.older_binary else None)
 (ROOT/'validation/modes-server-probe.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
finally:
 for peer in peers:
  try:peer.close()
  except OSError:pass
 for proc in processes:
  if proc.poll() is None:proc.wait(timeout=22)
 for log in logs:log.close()
