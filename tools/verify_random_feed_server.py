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
    # Match the course's isolated population policy after ordinary reloads too.
    args = [str(binary), '--server', '127.0.0.1:0', '--server-ticks', '3600', '--no-natural-spawns', '--save-dir', str(directory)]
    args += ['--load-save', str(save)] if restart else ['--random-feed-course', '--mode', a.mode]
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
    raise AssertionError('Random-feed server startup timeout')


def cow(peer):return next(c for c in peer.view['creatures'] if c['id']==900)['position']
def head(peer):
    c=next(c for c in peer.view['creatures'] if c['id']==900)
    return c['pose']['head'][1]+c['pose']['neck'][1] if c['pose'] else 0

def without_external_food(items):
    # The ostrich may naturally lay eggs while this long-running scene waits for pecking.
    # Those drops must remain visible; random feeding needs no supplied food item.
    assert all(item['value'] & 1023 == 118 and item['count'] > 0 for item in items),items

def drive(condition):
    deadline=time.monotonic()+110
    while time.monotonic()<deadline:
        for peer in peers:
            seq=peer.input(active=peer is owner,yaw=math.pi)
            wait(peers,lambda:peer.results.get(seq)is True)
        if condition():return
        time.sleep(.01)
    raise AssertionError(('bird did not peck',cow(owner),head(owner)))
def save_world():
    for peer in peers:
        seq=peer.input(active=False);wait(peers,lambda:peer.results.get(seq)is True)
    owner.saved=False;seq=owner.command('Save');wait(peers,lambda:owner.saved and owner.results.get(seq)is True)
    return json.loads(save.read_bytes())
def stop():
    global peers
    for peer in peers:peer.close()
    peers=[];proc.wait(timeout=130);assert proc.returncode==0;log.close()
def attach(address,tokens):
    global peers,owner,observer
    owner,observer=[Peer(address,t) for t in tokens];peers=[owner,observer]
    wait(peers,lambda:all(p.welcome for p in peers))
    for peer in peers:peer.input(active=False)
    wait(peers,lambda:all('creatures' in p.view for p in peers))
try:
    proc,log,address=start();save=next(directory.glob('*.server.json'));initial=json.loads(save.read_bytes())
    keys=sorted(initial['players'],key=int);tokens=[initial['players'][k]['token'] for k in keys]
    attach(address,tokens);start_position=list(cow(owner));inventory=json.loads(json.dumps(owner.you['inventory']))
    tick=owner.tick;drive(lambda:owner.tick>tick+15 and head(owner)<-.95)
    pecking=list(cow(owner));saved=save_world();assert saved['version']==SAVE_VERSION and 'electric_memory' not in saved and saved.get('natural') is None
    random_state=saved['creatures'][0]['navigation']['random_feed'];assert set(random_state)=={'random'}
    without_external_food(saved['pickables']['items'])
    for peer in peers:without_external_food(peer.view['pickables'])
    eggs={item['id']:(item['value'],item['count']) for item in saved['pickables']['items']}
    stop();proc,log,address=start(True);attach(address,tokens)
    after=save_world();assert after['creatures'][0]['navigation']['random_feed']==random_state and after.get('natural') is None
    assert not any(p.material_sounds for p in peers)
    tick=owner.tick;drive(lambda:owner.tick>tick+15 and head(owner)<-.95)
    assert owner.you['inventory']==inventory
    assert math.dist(cow(owner),cow(observer))<1
    final=save_world();without_external_food(final['pickables']['items'])
    final_eggs={item['id']:(item['value'],item['count']) for item in final['pickables']['items']}
    assert all(final_eggs.get(id)==item for id,item in eggs.items())
    for peer in peers:without_external_food(peer.view['pickables'])
    stop()
    report=dict(mode=a.mode,protocol=VERSION,save_version=SAVE_VERSION,binary_sha256=binary_sha,server_processes=2,independent_tcp_clients=2,initial=start_position,pecking=pecking,actual_restart_reacquires=True,only_random_state_saved=True,inventory_unchanged=True,no_external_food_required=True,incidental_laid_eggs_preserved=True,laid_eggs_before_restart=len(eggs),pose_replicated=True,no_sound_replay=True,post_runtime_state_injection=False)
    (ROOT/'validation'/f'random-feed-server-{a.mode}.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report))
finally:
    for peer in peers:
        try:peer.close()
        except OSError:pass
    if proc is not None and proc.poll() is None:proc.terminate();proc.wait(timeout=5)
    if log is not None:log.close()
