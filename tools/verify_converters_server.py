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
    args += ['--load-save', str(save)] if restart else ['--converters-course', '--mode', a.mode]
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
    raise AssertionError('Converter circuit server startup timeout')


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




import gzip
source=json.loads(gzip.decompress((ROOT/'tests/fixtures/converters24/reference.json.gz').read_bytes()))
rig=next(r for r in source['networks'] if r['mode']=='converters' and r['wire_id']==153 and r['rotation']==0)
INPUTS=[[0,67,1],[1,66,1],[0,65,1],[-1,66,1]]
LAMPS=[[0,67,-1],[-1,66,-1],[0,65,-1],[1,66,-1]]
def expected(mask):
    frame=next(f for f in rig['frames'] if f['frame']<80 and f['frame']%5==4 and f['mask']==mask)
    return [(frame['values'][i]>>17)&15 for i in rig['lamps']]

def level(peer,point):
    t=target(peer,point)
    return None if t is None else (t['value']>>17)&15

def request(peer,use=False,active=True,point=None):
    point=INPUTS[0] if point is None else point
    eye=peer.position
    dx,dy,dz=point[0]+.5-eye[0],point[1]+.5-eye[1],point[2]+.025-eye[2]
    return peer.command({'Input':dict(target=target(peer,point),axes=[0,0,0],yaw=math.atan2(-dx,-dz),pitch=math.atan2(dy,math.hypot(dx,dz)),jump=False,toggle_flight=False,toggle_crouch=False,dig=False,use_item=use,selected=0,active=active)})

def drive(condition):
    deadline,sent=time.monotonic()+10,0
    while time.monotonic()<deadline:
        if time.monotonic()-sent>.08:
            request(owner);request(observer,active=False);sent=time.monotonic()
        for peer in peers:peer.read()
        if condition():return
        time.sleep(.003)
    raise AssertionError(f'Converter timeout {[ [level(p,q) for q in LAMPS] for p in peers]}')

def levels(mask):
    values=expected(mask);drive(lambda:all([level(peer,q) for q in LAMPS]==values for peer in peers))
    states.append(dict(mask=mask,levels=values,ticks=[p.tick for p in peers]))

def use(point):
    old=target(owner,point)['value'];sequence=request(owner,True,point=point)
    wait(peers,lambda:owner.results.get(sequence) is True and target(owner,point)['value']!=old)
    sequence=request(owner,point=point)
    wait(peers,lambda:owner.results.get(sequence) is True and owner.you['acknowledged']>=sequence)
    tick=owner.tick;drive(lambda:owner.tick>=tick+10)

def pause_save():
    sequence=request(owner,active=False);request(observer,active=False)
    wait(peers,lambda:owner.results.get(sequence) is True and owner.you['acknowledged']>=sequence)
    owner.saved=False;sequence=owner.command('Save')
    wait(peers,lambda:owner.saved and owner.results.get(sequence) is True)
    stored = json.loads(save.read_bytes())
    assert stored.get('natural') is None
    return stored

def stop():
    global peers
    for peer in peers:peer.close()
    peers=[];proc.wait(timeout=45);assert proc.returncode==0;log.close()

states=[]
try:
    proc,log,address=start();save=next(directory.glob('*.server.json'));initial=json.loads(save.read_bytes())
    owner=Peer(address,initial['players'][str(initial['local_owner'])]['token']);observer=Peer(address);peers=[owner,observer]
    wait(peers,lambda:all(p.welcome for p in peers));tokens=[p.welcome['token'] for p in peers]
    levels(0);inventory=json.loads(json.dumps(owner.you['inventory']));mask=0
    for n in range(1,16):
        next_mask=n^(n>>1);index=(next_mask^mask).bit_length()-1;use(INPUTS[index]);mask=next_mask;levels(mask)
    use(INPUTS[3]);levels(0)
    for point in INPUTS:use(point)
    levels(15);saved=pause_save();assert saved['version']==SAVE_VERSION and 'electric_memory' not in saved and 'electricity' not in saved
    words=[target(owner,p)['value'] for p in [[0,66,1],[0,66,-1],[0,66,0]]]
    stop();proc,log,address=start(True);owner,observer=[Peer(address,t) for t in tokens];peers=[owner,observer]
    wait(peers,lambda:all(p.welcome for p in peers));levels(15)
    assert all(not p.material_sounds for p in peers)
    assert [target(owner,p)['value'] for p in [[0,66,1],[0,66,-1],[0,66,0]]]==words
    mask=15
    for i,point in enumerate(INPUTS):use(point);mask&=~(1<<i);levels(mask)
    saved=pause_save();assert saved['version']==SAVE_VERSION and owner.you['inventory']==inventory and 'electric_memory' not in saved
    stop()
    report=dict(mode=a.mode,protocol=VERSION,save_version=SAVE_VERSION,binary_sha256=binary_sha,server_processes=2,independent_tcp_clients=2,states=states,source_gray_combinations=16,through_wall_four_outputs=True,actual_restart_rebuilds_graph=True,post_restart_normal_switches=True,saved_orientation_and_inventory=True,no_click_replay=True,isolated_scene_natural_population_disabled=True, post_runtime_state_injection=False)
    (ROOT/'validation'/f'converters-server-{a.mode}.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report))
finally:
    for peer in peers:
        try:peer.close()
        except OSError:pass
    if proc is not None and proc.poll() is None:proc.terminate();proc.wait(timeout=5)
    if log is not None:log.close()
