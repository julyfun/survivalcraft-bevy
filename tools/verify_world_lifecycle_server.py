"""Load copies of native-created worlds in real dedicated processes with two TCP clients."""
import argparse,hashlib,json,os,re,shutil,subprocess,time
from pathlib import Path
from server_probe_client import Peer,wait
from protocol_version import SAVE_VERSION, VERSION
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,required=True);p.add_argument('--native-save-dir',type=Path,required=True);p.add_argument('--save-dir',type=Path,required=True);a=p.parse_args()
binary=a.binary.resolve();source=a.native_save_dir.resolve();directory=a.save_dir.resolve()
assert not directory.exists() and ROOT/'target' in directory.parents
directory.mkdir(parents=True);env=os.environ.copy();rustc=Path(subprocess.check_output(['rustup','which','rustc'],text=True).strip());env['PATH']=os.pathsep.join([str(binary.parent/'deps'),str(rustc.parent),env.get('PATH','')])
sha=hashlib.sha256(binary.read_bytes()).hexdigest();cases=[];processes=[];peers=[]
try:
 for subdirectory,name,mode,seed in [('World','Menu Alpha','Harmless',1552),('World1','Menu Beta','Creative',0)]:
  original=source/'Worlds'/subdirectory/'world.server.json';original_sha=hashlib.sha256(original.read_bytes()).hexdigest()
  private=directory/subdirectory;private.mkdir();save=private/'world.server.json';shutil.copyfile(original,save)
  stored=json.loads(save.read_bytes());owner=stored['local_owner'];tokens=[stored['players'][str(owner)]['token'],None]
  for restart in [False,True]:
   label=f'{subdirectory}-'+('restart' if restart else 'load');log=private/f'{label}.log'
   args=[str(binary),'--server','127.0.0.1:0','--server-ticks','180','--load-save',str(save)]
   with log.open('w',encoding='utf8') as stream:
    proc=subprocess.Popen(args,cwd=ROOT,env=env,stdout=stream,stderr=subprocess.STDOUT,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0);processes.append(proc)
    deadline=time.monotonic()+12;address=None
    while time.monotonic()<deadline:
     text=log.read_text(encoding='utf8');assert proc.poll() is None,text
     match=re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)',text)
     if match:address=('127.0.0.1',int(match[1]));break
     time.sleep(.02)
    assert address,'Dedicated process did not start'
    if not restart:
     duplicate=subprocess.run(args,cwd=ROOT,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=5,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
     assert duplicate.returncode!=0 and b'World is already open' in duplicate.stdout,duplicate.stdout
     (private/'duplicate.log').write_bytes(duplicate.stdout)
    peers.extend(Peer(address,token) for token in tokens);wait(peers,lambda:all(peer.welcome for peer in peers))
    assert peers[0].welcome['player']==owner and peers[0].welcome['player']!=peers[1].welcome['player']
    for peer in peers:
     assert peer.welcome['rules']['name']==name and peer.welcome['rules']['mode']==mode and peer.welcome['seed']==seed
     assert peer.you['inventory']['creative']==(mode=='Creative');sequence=peer.input();wait(peers,lambda:sequence in peer.results);assert peer.results[sequence]
    wait(peers,lambda:all(peer.chunks for peer in peers))
    count=len(peers[0].saved_ticks);sequence=peers[0].command('Save');wait(peers,lambda:sequence in peers[0].results and len(peers[0].saved_ticks)>count);assert peers[0].results[sequence]
    tokens=[peer.welcome['token'] for peer in peers]
    observations=[dict(player=peer.welcome['player'],chunks=len(peer.chunks)) for peer in peers]
    for peer in peers:peer.close()
    peers.clear();assert proc.wait(timeout=12)==0
   saved=json.loads(save.read_bytes());assert saved['version']==SAVE_VERSION and len(saved['players'])==2 and saved['local_owner']==owner
   assert saved['world_settings']==stored['world_settings'] and saved['seed']==seed
   cases.append(dict(world=name,mode=mode,seed=seed,restart=restart,players=observations,duplicate_server_rejected=not restart,metadata_retained=True))
  assert hashlib.sha256(original.read_bytes()).hexdigest()==original_sha
 assert hashlib.sha256(binary.read_bytes()).hexdigest()==sha
 report=dict(binary_sha256=sha,protocol=VERSION,successful_server_processes=4,rejected_duplicate_processes=2,cases=cases,source_native_saves_unchanged=True,physical_input_claimed=False)
 (ROOT/'validation/world-lifecycle-server.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
finally:
 for peer in peers:
  try:peer.socket.close()
  except OSError:pass
 for process in processes:
  if process.poll() is None:process.terminate();process.wait(timeout=5)
