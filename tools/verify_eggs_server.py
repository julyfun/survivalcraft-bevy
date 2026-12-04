"""Independent production server processes, two ordinary TCP clients and restart."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import re
import subprocess
import time
from server_probe_client import Peer, wait
from protocol_version import SAVE_VERSION, VERSION

ROOT = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary', type=Path, required=True)
p.add_argument('--save-dir', type=Path, required=True)
p.add_argument('--mode', choices=['Survival', 'Creative'], default='Survival')
a = p.parse_args()
binary, directory = a.binary.resolve(), a.save_dir.resolve()
assert directory.is_relative_to(ROOT / 'target') and not directory.exists()
directory.parent.mkdir(parents=True, exist_ok=True)
binary_sha = hashlib.sha256(binary.read_bytes()).hexdigest()
env = os.environ.copy()
rustc = Path(subprocess.check_output(['rustup', 'which', 'rustc'], text=True).strip())
env['PATH'] = os.pathsep.join([str(binary.parent / 'deps'), str(rustc.parent), env.get('PATH', '')])
peers = []
proc = log = None


def start(restart=False):
    path = directory.parent / f'{directory.name}-{"restart" if restart else "initial"}.log'
    stream = path.open('w', encoding='utf8')
    # The initial course disables natural spawning; keep that policy on reload.
    args = [str(binary), '--server', '127.0.0.1:0', '--server-ticks', '600', '--no-natural-spawns', '--save-dir', str(directory)]
    args += ['--load-save', str(save)] if restart else ['--eggs-course', '--mode', a.mode]
    process = subprocess.Popen(args, cwd=ROOT, env=env, stdout=stream, stderr=subprocess.STDOUT,
                               creationflags=subprocess.CREATE_NO_WINDOW if os.name == 'nt' else 0)
    deadline = time.monotonic() + 25
    while time.monotonic() < deadline:
        text = path.read_text(encoding='utf8')
        assert process.poll() is None, text
        match = re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)', text)
        if match:
            return process, stream, ('127.0.0.1', int(match[1]))
        time.sleep(.025)
    process.terminate()
    stream.close()
    raise AssertionError('Egg server startup timeout')


def request(peer,slot=0,held=False,started=False,active=True):
    return peer.command({'Input':dict(target=None,axes=[0,0,0],jump=False,toggle_flight=False,toggle_crouch=False,dig=False,use_item=False,selected=slot,active=active,aim=held,aim_started=started,cancel_aim=False,yaw=0,pitch=-.35)})
def drive(condition,slot=0,held=False):
    deadline=time.monotonic()+14
    while time.monotonic()<deadline:
        for peer in peers:
            seq=request(peer,slot,held,active=peer is owner)
            wait(peers,lambda:peer.results.get(seq)is True)
        if condition():return
        time.sleep(.01)
    raise AssertionError(('egg input timeout',slot,held,owner.you.get('aim'),len(owner.view['creatures'])))
def throw(slot):
    drive(lambda:owner.you.get('aim') is None,slot,False)
    attacks=(owner.you.get('ranged') or {}).get('attacks',0)
    request(owner,slot,True,True)
    drive(lambda:owner.you.get('aim') is not None,slot,True)
    drive(lambda:(owner.you.get('ranged') or {}).get('attacks',0)==attacks+1,slot,False)
def save_world():
    for peer in peers:
        seq=peer.input(active=False);wait(peers,lambda:peer.results.get(seq)is True)
    owner.saved=False;seq=owner.command('Save');wait(peers,lambda:owner.saved and owner.results.get(seq)is True)
    return json.loads(save.read_bytes())
def stop():
    global peers
    for peer in peers:peer.close()
    peers=[];proc.wait(timeout=35);assert proc.returncode==0;log.close()
def attach(address,tokens):
    global peers,owner,observer
    owner,observer=[Peer(address,t) for t in tokens];peers=[owner,observer]
    wait(peers,lambda:all(p.welcome for p in peers))
    for peer in peers:peer.input(active=False)
    wait(peers,lambda:all('creatures' in p.view for p in peers))
try:
    proc,log,address=start();save=next(directory.glob('*.server.json'));initial=json.loads(save.read_bytes())
    keys=sorted(initial['players'],key=int);tokens=[initial['players'][k]['token'] for k in keys]
    attach(address,tokens)
    laid=118|(35<<18)|(2<<14)
    drive(lambda:any(p['value']==laid and not p['removed'] for p in owner.view['pickables']))
    drop=next(p for p in owner.view['pickables'] if p['value']==laid and not p['removed'])
    assert any(p['id']==drop['id'] for p in observer.view['pickables'])
    throw(0);drive(lambda:all(len(p.view['creatures'])==2 and not p.view['projectiles'] for p in peers))
    first=next(c['id'] for c in owner.view['creatures'] if c['id']!=1793469)
    saved=save_world();assert saved['version']==SAVE_VERSION and saved['next_creature']==first+1 and saved.get('natural') is None
    egg_random=saved['blast']['state']['egg_random'];throw_random=saved['blast']['state']['throw_random']
    stop();proc,log,address=start(True);attach(address,tokens)
    after=save_world();assert after['blast']['state']['egg_random']==egg_random and after['blast']['state']['throw_random']==throw_random and after['next_creature']==first+1 and after.get('natural') is None
    throw(1);drive(lambda:not owner.view['projectiles'],1)
    assert len(owner.view['creatures'])==2
    assert save_world()['blast']['state']['egg_random']==egg_random
    throw(0);drive(lambda:all(len(p.view['creatures'])==3 and not p.view['projectiles'] for p in peers))
    final=save_world();assert final['next_creature']==first+2
    assert final['blast']['state']['egg_random']!=egg_random
    assert len({c['view']['id'] for c in final['creatures']})==3
    assert owner.you['inventory']['slots'][0]['count']==(2 if a.mode=='Survival' else 9999)
    stop()
    report=dict(mode=a.mode,protocol=VERSION,save_version=SAVE_VERSION,binary_sha256=binary_sha,server_processes=2,independent_tcp_clients=2,natural_drop=drop,raw_throw_hatched=True,cooked_throw_did_not_hatch=True,actual_restart_preserved_randoms_and_counter=True,monotonic_ids=[first,first+1],both_replicas_observed=True,post_runtime_state_injection=False)
    (ROOT/'validation'/f'eggs-server-{a.mode}.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report))
finally:
    for peer in peers:
        try:peer.close()
        except OSError:pass
    if proc is not None and proc.poll() is None:proc.terminate();proc.wait(timeout=5)
    if log is not None:log.close()
