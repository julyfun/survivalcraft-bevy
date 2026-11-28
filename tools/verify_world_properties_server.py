"""Two TCP clients reload actual native mode-edit stages in dedicated processes."""
import argparse,hashlib,json,os,re,shutil,subprocess,time
from pathlib import Path
from server_probe_client import Peer,wait
from protocol_version import VERSION
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,required=True);p.add_argument('--native-save-dir',type=Path,required=True);p.add_argument('--save-dir',type=Path,required=True);a=p.parse_args()
binary=a.binary.resolve();source=a.native_save_dir.resolve();directory=a.save_dir.resolve();assert not directory.exists() and ROOT/'target' in directory.parents
directory.mkdir(parents=True);env=os.environ.copy();rustc=Path(subprocess.check_output(['rustup','which','rustc'],text=True).strip());env['PATH']=os.pathsep.join([str(binary.parent/'deps'),str(rustc.parent),env.get('PATH','')]);sha=hashlib.sha256(binary.read_bytes()).hexdigest();cases=[];processes=[];peers=[]
try:
 for stage,mode,fish in [('normal-saved','Survival',1),('creative-saved','Creative',0),('normal-restored-saved','Survival',1),('adventure-renamed','Adventure',1),('cruel-renamed','Cruel',1)]:
  original=source/'capture-stages'/f'{stage}.server.json';original_sha=hashlib.sha256(original.read_bytes()).hexdigest();private=directory/stage;private.mkdir();save=private/'world.server.json';shutil.copyfile(original,save)
  if mode=='Adventure':shutil.copyfile(source/'capture-stages/adventure.server.json',save.with_suffix('.adventure-restart.json'))
  initial=json.loads(save.read_bytes());owner=initial['local_owner'];tokens=[initial['players'][str(owner)]['token'],None]
  for restart in [False,True]:
   log=private/('restart.log' if restart else 'load.log');args=[str(binary),'--server','127.0.0.1:0','--server-ticks','120','--load-save',str(save)]
   with log.open('w',encoding='utf8') as stream:
    process=subprocess.Popen(args,cwd=ROOT,env=env,stdout=stream,stderr=subprocess.STDOUT,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0);processes.append(process);deadline=time.monotonic()+12;address=None
    while time.monotonic()<deadline:
     text=log.read_text(encoding='utf8');assert process.poll() is None,text;match=re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)',text)
     if match:address=('127.0.0.1',int(match[1]));break
     time.sleep(.02)
    assert address
    if not restart:
     duplicate=subprocess.run(args,cwd=ROOT,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=5,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0);assert duplicate.returncode!=0 and b'World is already open' in duplicate.stdout
    peers.extend(Peer(address,token) for token in tokens);wait(peers,lambda:all(peer.welcome for peer in peers));assert peers[0].welcome['player']==owner
    for peer in peers:
     assert peer.welcome['rules']['mode']==mode and peer.welcome['seed']==1552
     assert 'inactive_inventory' not in peer.you
     sequence=peer.input();wait(peers,lambda:sequence in peer.results);assert peer.results[sequence]
    assert peers[0].you['inventory']['slots'][1]['count']==fish
    count=len(peers[0].saved_ticks);sequence=peers[0].command('Save');wait(peers,lambda:sequence in peers[0].results and len(peers[0].saved_ticks)>count);assert peers[0].results[sequence]
    tokens=[peer.welcome['token'] for peer in peers]
    for peer in peers:peer.close()
    peers.clear();assert process.wait(timeout=10)==0
   saved=json.loads(save.read_bytes());assert len(saved['players'])==2 and saved['world_settings']==initial['world_settings']
   assert saved['players'][str(owner)].get('inactive_inventory')==initial['players'][str(owner)].get('inactive_inventory')
   cases.append(dict(stage=stage,mode=mode,restart=restart,format=saved['version'],owner=owner,normal_fish_count=fish,inactive_inventory_retained=True,not_exposed_on_wire=True))
  assert hashlib.sha256(original.read_bytes()).hexdigest()==original_sha
 assert hashlib.sha256(binary.read_bytes()).hexdigest()==sha
 report=dict(binary_sha256=sha,protocol=VERSION,successful_processes=10,rejected_duplicate_processes=5,cases=cases,native_stage_files_unchanged=True)
 (ROOT/'validation/world-properties-server.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
finally:
 for peer in peers:
  try:peer.socket.close()
  except OSError:pass
 for process in processes:
  if process.poll() is None:process.terminate();process.wait(timeout=5)
