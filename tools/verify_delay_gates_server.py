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
    args += ['--load-save', str(save)] if restart else ['--delay-gates-course', '--mode', a.mode]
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
    raise AssertionError('Delay gates server startup timeout')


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


def level(peer):
    t = target(peer, [4, 65, 0])
    return None if t is None else (t['value'] >> 17) & 15


def request(peer, use=False, active=True, point=None):
    point=[0,65,0] if point is None else point
    eye=peer.position
    dx,dy,dz=point[0]+.5-eye[0],point[1]+(.025 if point[0]==2 else .1)-eye[1],point[2]+.5-eye[2]
    return peer.command({'Input':dict(target=target(peer,point),axes=[0,0,0],yaw=math.atan2(-dx,-dz),pitch=math.atan2(dy,math.hypot(dx,dz)),jump=False,toggle_flight=False,toggle_crouch=False,dig=False,use_item=use,selected=0,active=active)})

def program(delay):
    sequence=request(owner,point=[2,65,0])
    wait(peers,lambda:owner.results.get(sequence) is True and owner.you['acknowledged']>=sequence)
    before=target(owner,[2,65,0])
    sequence=owner.command({'EditDelay':dict(target={'Block':before},delay=delay)})
    wait(peers,lambda:owner.results.get(sequence) is True)
    drive(lambda:all((target(peer,[2,65,0])['value']>>19)&255==delay for peer in peers))
    return before


def drive(condition):
    deadline, sent = time.monotonic() + 10, 0
    while time.monotonic() < deadline:
        if time.monotonic() - sent > .08:
            request(owner)
            request(observer, active=False)
            sent = time.monotonic()
        for peer in peers:
            peer.read()
        if condition():
            return
        time.sleep(.003)
    raise AssertionError(f'Delay gates timeout: levels {[level(p) for p in peers]}')


def use():
    sequence = request(owner, True)
    wait(peers, lambda: owner.results.get(sequence) is True)


def pause_save():
    sequence = request(owner, active=False)
    request(observer, active=False)
    wait(peers, lambda: owner.results.get(sequence) is True and owner.you['acknowledged'] >= sequence)
    owner.saved = False
    sequence = owner.command('Save')
    wait(peers, lambda: owner.saved and owner.results.get(sequence) is True)
    stored = json.loads(save.read_bytes())
    assert stored.get('natural') is None
    return stored


def stop():
    global peers
    for peer in peers:
        peer.close()
    peers = []
    proc.wait(timeout=45)
    assert proc.returncode == 0
    log.close()


try:
    proc, log, address = start()
    save = next(directory.glob('*.server.json'))
    initial = json.loads(save.read_bytes())
    owner = Peer(address, initial['players'][str(initial['local_owner'])]['token'])
    observer = Peer(address)
    peers = [owner, observer]
    wait(peers, lambda: all(peer.welcome for peer in peers))
    tokens = [peer.welcome['token'] for peer in peers]
    drive(lambda:all(level(peer)==15 for peer in peers))
    inventory=json.loads(json.dumps(owner.you['inventory']))
    original=inventory['slots'][6]
    sequence=owner.command({'EditDelay':dict(target={'Item':dict(slot=6,expected=original)},delay=80)})
    wait(peers,lambda:owner.results.get(sequence) is True)
    wait(peers,lambda:owner.you['inventory']['slots'][6]['value']!=original['value'])
    assert owner.you['inventory']['slots'][6]==dict(value=224|(80<<19),count=1 if a.mode=='Survival' else 9999)
    sequence=owner.command({'EditDelay':dict(target={'Item':dict(slot=6,expected=original)},delay=255)})
    wait(peers,lambda:owner.results.get(sequence) is False)
    old=program(0)
    sequence=owner.command({'EditDelay':dict(target={'Block':old},delay=255)})
    wait(peers,lambda:owner.results.get(sequence) is False)
    use();drive(lambda:all(level(peer)==0 for peer in peers))
    use();drive(lambda:all(level(peer)==15 for peer in peers))
    program(255)
    drive(lambda:all(level(peer)==0 for peer in peers))
    drive(lambda:all(level(peer)==15 for peer in peers))
    program(80);drive(lambda:all(level(peer)==15 for peer in peers))
    use();drive(lambda:all(level(peer)==0 for peer in peers))
    before_inventory=json.loads(json.dumps(owner.you['inventory']))
    state=pause_save();assert 'electricity' not in state and 'delay_gates' not in state
    word=target(owner,[2,65,0])['value']
    stop()
    proc,log,address=start(True)
    owner,observer=[Peer(address,token) for token in tokens];peers=[owner,observer]
    wait(peers,lambda:all(peer.welcome for peer in peers))
    drive(lambda:all(level(peer)==0 for peer in peers))
    assert owner.you['inventory']==before_inventory and target(owner,[2,65,0])['value']==word
    assert all(not peer.material_sounds for peer in peers)
    program(1)
    use();drive(lambda:all(level(peer)==15 for peer in peers))
    use();drive(lambda:all(level(peer)==0 for peer in peers))
    restored=pause_save();assert restored['version']==SAVE_VERSION and owner.you['inventory']==before_inventory
    stop()
    report=dict(mode=a.mode,protocol=VERSION,save_version=SAVE_VERSION,binary_sha256=binary_sha,server_processes=2,independent_tcp_clients=2,source_item_stack=True,stale_item_and_world_rejected=True,zero_and_255_delay_shared_lamp=True,saved_parameter_and_inventory=True,actual_restart_rebuilds_graph=True,post_restart_program_and_switch=True,no_click_replay=True,isolated_scene_natural_population_disabled=True, post_runtime_state_injection=False)
    (ROOT/'validation'/f'delay-gates-server-{a.mode}.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8')
    print(json.dumps(report))

finally:
    for peer in peers:
        try:
            peer.close()
        except OSError:
            pass
    if proc is not None and proc.poll() is None:
        proc.terminate()
        proc.wait(timeout=5)
    if log is not None:
        log.close()
