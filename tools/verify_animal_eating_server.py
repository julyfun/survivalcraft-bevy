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
    # Keep the declared course's population policy across an ordinary reload.
    args = [str(binary), '--server', '127.0.0.1:0', '--server-ticks', '600', '--no-natural-spawns', '--save-dir', str(directory)]
    args += ['--load-save', str(save)] if restart else ['--animal-eating-course', '--mode', a.mode]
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
    raise AssertionError('Eating server startup timeout')


def cow(peer):return next(c for c in peer.view['creatures'] if c['id']==900)['position']
def drive(condition):
    deadline=time.monotonic()+16
    while time.monotonic()<deadline:
        owner.input(active=True,yaw=math.pi)
        for peer in peers:peer.read()
        if condition():return
        time.sleep(.01)
    raise AssertionError(('animal did not consume',cow(owner),owner.view.get('pickables')))

def drop():
    seq=owner.command({'WorldDrop':dict(inventory='Bag' if a.mode=='Survival' else 'Creative',slot=0,expected=owner.you['inventory']['slots'][0],single=True,direction=[0,-.25,math.sqrt(.9375)])})
    wait(peers,lambda:owner.results.get(seq)is True)
    drive(lambda:bool(owner.view['pickables']))
    return owner.view['pickables'][0]['id']

def gone(id):return all(p['id']!=id for p in owner.view['pickables'])
def save_world():
    for peer in peers:
        seq=peer.input(active=False);wait(peers,lambda:peer.results.get(seq)is True)
    owner.saved=False;seq=owner.command('Save');wait(peers,lambda:owner.saved and owner.results.get(seq)is True)
    return json.loads(save.read_bytes())
def stop():
    global peers
    for peer in peers:peer.close()
    peers=[];proc.wait(timeout=30);assert proc.returncode==0;log.close()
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
    before=owner.you['inventory']['slots'][0]['count']
    food=drop();drive(lambda:gone(food))
    saved=save_world();assert saved['version']==SAVE_VERSION and not saved['pickables']['items'] and saved.get('natural') is None
    state=saved['creatures'][0]['navigation']['eating'];assert set(state)=={'random'}
    assert owner.you['inventory']['slots'][0]['count']==(before-1 if a.mode=='Survival' else before)
    assert all(not p.view['pickables'] for p in peers)
    stop();proc,log,address=start(True);attach(address,tokens)
    after=save_world();assert after['creatures'][0]['navigation']['eating']==state and after.get('natural') is None
    assert all(not p.view['pickables'] for p in peers)
    stop()
    report=dict(mode=a.mode,protocol=VERSION,save_version=SAVE_VERSION,binary_sha256=binary_sha,server_processes=2,independent_tcp_clients=2,ordinary_world_drop=True,animal_consumed=True,replicas_agree=True,actual_restart=True,only_random_state_saved=True,random_preserved=True,isolated_scene_natural_population_disabled=True,post_runtime_state_injection=False)
    (ROOT/'validation'/f'eating-server-{a.mode}.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report))
finally:
    for peer in peers:
        try:peer.close()
        except OSError:pass
    if proc is not None and proc.poll() is None:proc.terminate();proc.wait(timeout=5)
    if log is not None:log.close()
