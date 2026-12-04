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
    args = [str(binary), '--server', '127.0.0.1:0', '--server-ticks', '450', '--save-dir', str(directory)]
    args += ['--load-save', str(save)] if restart else ['--milking-course', '--mode', a.mode]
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
    raise AssertionError('Milking server startup timeout')


def request(peer,slot=0,use=False,active=True):
    cow=next(c for c in peer.view['creatures'] if c['id']==900)
    eye=peer.position;dx,dy,dz=[cow['position'][i]+(0.9 if i==1 else 0)-eye[i] for i in range(3)]
    return peer.command({'Input':dict(target=None,axes=[0,0,0],yaw=math.atan2(-dx,-dz),pitch=math.atan2(dy,math.hypot(dx,dz)),jump=False,toggle_flight=False,toggle_crouch=False,dig=False,use_item=use,selected=slot,active=active)})
def settled(peer,slot=0):
    tick=peer.tick
    deadline=time.monotonic()+5
    while time.monotonic()<deadline:
        seq=request(peer,slot);wait(peers,lambda:peer.results.get(seq)is True)
        if peer.tick>=tick+6:return
    raise AssertionError('Milk snapshot timeout')
def item(peer,slot):return peer.you['inventory']['slots'][slot]['value']&1023
def milk(peer,slot,expected):
    seq=request(peer,slot,True);wait(peers,lambda:peer.results.get(seq)is True)
    settled(peer,slot);assert item(peer,slot)==expected,(slot,peer.you['inventory'])
def save_world():
    for peer in peers:
        seq=request(peer,active=False);wait(peers,lambda:peer.results.get(seq)is True)
    owner.saved=False;seq=owner.command('Save');wait(peers,lambda:owner.saved and owner.results.get(seq)is True)
    return json.loads(save.read_bytes())
def stop():
    global peers
    for peer in peers:peer.close()
    peers=[];proc.wait(timeout=30);assert proc.returncode==0;log.close()
try:
    proc,log,address=start();save=next(directory.glob('*.server.json'));initial=json.loads(save.read_bytes())
    owner=Peer(address,initial['players'][str(initial['local_owner'])]['token'])
    other_id=next(i for i in initial['players'] if i!=str(initial['local_owner']))
    observer=Peer(address,initial['players'][other_id]['token']);peers=[owner,observer]
    wait(peers,lambda:all(p.welcome for p in peers))
    for peer in peers:peer.input(active=False)
    wait(peers,lambda:all('creatures' in p.view for p in peers))
    tokens=[p.welcome['token'] for p in peers]
    seqs=[request(p,use=True) for p in peers]
    wait(peers,lambda:all(p.results.get(seq)is True for p,seq in zip(peers,seqs)))
    for peer in peers:settled(peer)
    assert sorted(item(p,0) for p in peers)==[90,110]
    winner=next(p for p in peers if item(p,0)==110);loser=next(p for p in peers if item(p,0)==90)
    event_ids=[[s['id'] for s in p.material_sounds if s['name']=='Audio/Milked'] for p in peers]
    assert event_ids[0]==event_ids[1] and len(event_ids[0])==1,event_ids
    food=winner.you['food'];layers=winner.you['clothes']['layers'][1]
    seq=winner.command({'ClothingMove':dict(**{'from':0},to=49,source=winner.you['inventory']['slots'][0],target=dict(value=layers[-1] if layers else 0,count=int(bool(layers))),single=True,split=False)})
    wait(peers,lambda:winner.results.get(seq)is True);settled(winner)
    assert item(winner,0)==90 and (a.mode=='Creative' or winner.you['food']>food)
    milk(winner,0,90);milk(loser,1,90)
    saved=save_world();assert saved['version']==SAVE_VERSION
    stamp=next(c for c in saved['creatures'] if c['view']['id']==900)['udder']['last']
    stop();proc,log,address=start(True);owner,observer=[Peer(address,t) for t in tokens];peers=[owner,observer]
    wait(peers,lambda:all(p.welcome for p in peers))
    for peer in peers:peer.input(active=False)
    wait(peers,lambda:all('creatures' in p.view for p in peers))
    assert not any(s['name']=='Audio/Milked' for p in peers for s in p.material_sounds)
    for peer in peers:milk(peer,0,90)
    after=save_world();assert next(c for c in after['creatures'] if c['view']['id']==900)['udder']['last']==stamp
    assert not any(s['name']=='Audio/Milked' for p in peers for s in p.material_sounds)
    stop()
    report=dict(mode=a.mode,protocol=VERSION,save_version=SAVE_VERSION,binary_sha256=binary_sha,server_processes=2,independent_tcp_clients=2,competing_clients_one_milk=True,same_sound_event=True,drink_returns_bucket=True,dry_does_not_consume=True,actual_restart_keeps_cooldown=True,no_sound_replay=True,post_runtime_state_injection=False)
    (ROOT/'validation'/f'milking-server-{a.mode}.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report))
finally:
    for peer in peers:
        try:peer.close()
        except OSError:pass
    if proc is not None and proc.poll() is None:proc.terminate();proc.wait(timeout=5)
    if log is not None:log.close()
