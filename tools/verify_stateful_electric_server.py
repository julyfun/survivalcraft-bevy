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
    # Reload with the same isolated population policy as the initial course.
    args = [str(binary), '--server', '127.0.0.1:0', '--server-ticks', '900', '--no-natural-spawns', '--save-dir', str(directory)]
    args += ['--load-save', str(save)] if restart else ['--stateful-electric-course', '--mode', a.mode]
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
    raise AssertionError('Stateful circuit server startup timeout')


def target(peer, point):
    x, y, z = point
    chunk = peer.chunks.get((x >> 4, z >> 4))
    if chunk is None:
        return None
    index = y + 256 * ((x & 15) + 16 * (z & 15))
    for count, value in chunk['runs']:
        if index < count:
            return dict(cell=point, value=value, revision=chunk['revision'])
        index -= count
    raise AssertionError('Invalid chunk RLE')



def level(peer,point):
    t=target(peer,point)
    return None if t is None else (t['value']>>17)&15


def request(peer,use=False,active=True,point=None):
    point=[0,65,0] if point is None else point
    eye=peer.position
    height=.025 if point in [[0,65,0],[6,65,0]] else .1
    dx,dy,dz=point[0]+.5-eye[0],point[1]+height-eye[1],point[2]+.5-eye[2]
    return peer.command({'Input':dict(target=target(peer,point),axes=[0,0,0],yaw=math.atan2(-dx,-dz),pitch=math.atan2(dy,math.hypot(dx,dz)),jump=False,toggle_flight=False,toggle_crouch=False,dig=False,use_item=use,selected=0,active=active)})


def drive(condition):
    deadline,sent=time.monotonic()+10,0
    while time.monotonic()<deadline:
        if time.monotonic()-sent>.08:
            request(owner);request(observer,active=False);sent=time.monotonic()
        for peer in peers:peer.read()
        if condition():return
        time.sleep(.003)
    raise AssertionError(f'Stateful timeout levels {[[level(p,q) for q in lamps] for p in peers]}')


def levels(expected):
    drive(lambda:all([level(peer,q) for q in lamps]==expected for peer in peers))
    states.append(dict(levels=expected,ticks=[p.you['tick'] if 'tick' in p.you else p.tick for p in peers]))


def settle():
    tick=owner.tick
    drive(lambda:owner.tick>=tick+10)


def use(point):
    sequence=request(owner,True,point=point)
    wait(peers,lambda:owner.results.get(sequence) is True and owner.you['acknowledged']>=sequence)
    settle()


def pause_save():
    sequence=request(owner,active=False);request(observer,active=False)
    wait(peers,lambda:owner.results.get(sequence) is True and owner.you['acknowledged']>=sequence)
    owner.saved=False;sequence=owner.command('Save')
    wait(peers,lambda:owner.saved and owner.results.get(sequence) is True)
    stored = json.loads(save.read_bytes())
    assert stored.get('natural') is None
    return stored


def memory(saved,point):
    return next((v for p,v in saved['electric_memory'] if p==point),None)


def stop():
    global peers
    for peer in peers:peer.close()
    peers=[];proc.wait(timeout=45);assert proc.returncode==0;log.close()


lamps=[[0,65,-2],[0,65,2],[6,65,-2]]
states=[]
try:
    proc,log,address=start();save=next(directory.glob('*.server.json'));initial=json.loads(save.read_bytes())
    owner=Peer(address,initial['players'][str(initial['local_owner'])]['token']);observer=Peer(address);peers=[owner,observer]
    wait(peers,lambda:all(peer.welcome for peer in peers));tokens=[peer.welcome['token'] for peer in peers]
    # A new ordinary observer spawns beside the owner. Walk it out of the
    # clock switch ray instead of changing server reach or body collision.
    before_z=observer.position[2]
    deadline,sent=time.monotonic()+10,0
    while abs(observer.position[2]-before_z)<3 and time.monotonic()<deadline:
        if time.monotonic()-sent>.08:
            observer.input(axes=[0,0,1],active=True);request(owner);sent=time.monotonic()
        for peer in peers:peer.read()
        time.sleep(.003)
    assert abs(observer.position[2]-before_z)>=3, observer.position
    sequence=observer.input(active=False)
    wait(peers,lambda:observer.results.get(sequence) is True and observer.you['acknowledged']>=sequence)
    levels([13,0,0]);inventory=json.loads(json.dumps(owner.you['inventory']))
    use([1,65,0]);levels([15,0,0]);use([1,65,0]);levels([0,15,0])
    use([5,65,0]);levels([0,15,0]);use([6,65,2]);levels([0,15,15]);use([6,65,2]);use([5,65,0]);levels([0,15,15])
    state=pause_save();assert state['version']==SAVE_VERSION and 'electricity' not in state
    assert memory(state,[0,65,0])==0 and math.copysign(1,memory(state,[0,65,0]))==-1
    assert memory(state,[6,65,0])==1
    stop()
    proc,log,address=start(True);owner,observer=[Peer(address,token) for token in tokens];peers=[owner,observer]
    wait(peers,lambda:all(peer.welcome for peer in peers))
    levels([0,0,15]);assert all(not p.material_sounds for p in peers)
    use([-1,65,0]);levels([15,15,15]);use([-1,65,0]);levels([13,0,15])
    use([7,65,0]);levels([13,0,15]);use([6,65,2]);levels([13,0,0]);use([5,65,0]);levels([13,0,0])
    use([6,65,2]);use([6,65,2]);levels([13,0,15]);use([6,65,2]);use([5,65,0]);use([7,65,0]);levels([13,0,15])
    restored=pause_save();assert restored['version']==SAVE_VERSION and owner.you['inventory']==inventory
    assert abs(memory(restored,[0,65,0])-14/15)<1e-7 and memory(restored,[6,65,0])==1
    stop()
    report=dict(mode=a.mode,protocol=VERSION,save_version=SAVE_VERSION,binary_sha256=binary_sha,server_processes=2,independent_tcp_clients=2,states=states,signed_zero_original_reload_loses_overflow=True,underflow_and_recovery=True,latch_clock_presence_and_toggle=True,actual_restart_rebuilds_graph=True,post_restart_normal_input=True,saved_memory_and_inventory=True,no_click_replay=True,observer_moved_by_normal_input=True,isolated_scene_natural_population_disabled=True, post_runtime_state_injection=False)
    (ROOT/'validation'/f'stateful-electric-server-{a.mode}.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report))
finally:
    for peer in peers:
        try:peer.close()
        except OSError:pass
    if proc is not None and proc.poll() is None:proc.terminate();proc.wait(timeout=5)
    if log is not None:log.close()
