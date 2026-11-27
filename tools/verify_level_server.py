"""Independent production TCP peers: shoe jumps, transfers, one-metre wall, save/restart."""
import argparse
import json
import math
import os
from pathlib import Path
import re
import socket
import struct
import subprocess
import time
from protocol_version import VERSION

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--binary', type=Path, required=True)
parser.add_argument('--save-dir', type=Path, required=True)
parser.add_argument('--output', type=Path, default=Path('validation/level-server-probe.json'))
args = parser.parse_args()
args.save_dir.mkdir(parents=True, exist_ok=True)
save = args.save_dir/'survival-levels-course-42.server.json'
assert not save.exists(), 'Use a fresh isolated save directory'


class Peer:
    def __init__(self, address, token=None):
        self.socket = socket.create_connection(address, timeout=4)
        self.socket.settimeout(.004)
        self.buf = b''
        self.seq = self.tick = 0
        self.welcome = self.view = None
        self.results, self.chunks = {}, {}
        self.snapshots = []
        self.saved = False
        self.send({'Hello': dict(version=VERSION, name='Level probe', token=token)})

    def send(self, value):
        raw = json.dumps(value, separators=(',', ':')).encode()
        self.socket.sendall(len(raw).to_bytes(4, 'little')+raw)

    def read(self):
        try:
            raw = self.socket.recv(1024*1024)
            if not raw:
                raise AssertionError('Unexpected TCP disconnect')
            self.buf += raw
        except socket.timeout:
            pass
        while len(self.buf) >= 4:
            n = int.from_bytes(self.buf[:4], 'little')
            assert n <= 16*1024*1024
            if len(self.buf) < n+4:
                break
            message = json.loads(self.buf[4:n+4])
            self.buf = self.buf[n+4:]
            assert 'Error' not in message, message
            if 'Welcome' in message:
                self.welcome = self.view = message['Welcome']
                assert self.welcome['version'] == VERSION
                self.seq = self.welcome['you']['acknowledged']
            if 'Snapshot' in message:
                self.view = message['Snapshot']
                self.snapshots.append(self.view)
            if self.view:
                self.tick = self.view['tick']
            if 'Chunk' in message:
                chunk = message['Chunk']
                self.chunks[tuple(chunk['key'])] = chunk
            if 'Result' in message:
                result = message['Result']
                self.results[result['sequence']] = result['accepted']
            if 'Saved' in message:
                self.saved = True

    def command(self, intent):
        self.seq += 1
        self.send({'Command': dict(sequence=self.seq, tick=self.tick, intent=intent)})
        return self.seq

    def input(self, axes=(0, 0, 0), active=False, jump=False, yaw=0):
        return self.command({'Input': dict(target=None, axes=axes, yaw=yaw, pitch=0,
                            jump=jump, toggle_flight=False, toggle_crouch=False,
                            dig=False, use_item=False, selected=0, active=active)})

    @property
    def you(self):
        return self.view['you']

    @property
    def position(self):
        return self.you['position']

    def close(self):
        self.send('Goodbye')
        self.socket.close()


def wait(peers, predicate, timeout=5):
    deadline = time.monotonic()+timeout
    while time.monotonic() < deadline:
        for peer in peers:
            peer.read()
        if predicate():
            return
        time.sleep(.003)
    raise AssertionError('Level TCP probe timed out')


def start(ticks, suffix):
    path = args.save_dir/f'server-{suffix}.log'
    log = path.open('w', encoding='utf-8')
    process = subprocess.Popen([str(args.binary.resolve()), '--server', '127.0.0.1:0',
                                '--levels-course', '--server-ticks', str(ticks),
                                '--save-dir', str(args.save_dir.resolve())],
                               stdout=log, stderr=subprocess.STDOUT,
                               creationflags=subprocess.CREATE_NO_WINDOW if os.name == 'nt' else 0)
    deadline = time.monotonic()+12
    while time.monotonic() < deadline:
        content = path.read_text(encoding='utf-8')
        assert process.poll() is None, content
        match = re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)', content)
        if match:
            return process, log, ('127.0.0.1', int(match[1]))
        time.sleep(.03)
    raise AssertionError('Production server failed to start')


def drive(owner, observer, predicate, axes=(0, 0, 0), jump=False, timeout=5):
    deadline = time.monotonic()+timeout
    while time.monotonic() < deadline:
        owner.input(axes, True, jump)
        observer.input()
        for peer in (owner, observer):
            peer.read()
        if predicate():
            return
        time.sleep(.025)
    raise AssertionError(f'Normal level input route timed out at {owner.position}')


def flat_jump(owner, observer, base):
    first = len(owner.snapshots)
    drive(owner, observer, lambda: owner.position[1] > base+.1, jump=True)
    began = time.monotonic()
    drive(owner, observer, lambda: time.monotonic()-began > 1.15 and abs(owner.position[1]-base) < .01)
    return max(s['you']['position'][1] for s in owner.snapshots[first:])


def clothing(owner, observer, remove):
    source = owner.you['clothes']['layers'][3][-1] if remove else owner.you['inventory']['slots'][16]['value']
    target = owner.you['inventory']['slots'][16] if remove else dict(value=owner.you['clothes']['layers'][3][-1], count=1)
    command = {'ClothingMove': {'from': 51 if remove else 16, 'to': 16 if remove else 51,
                              'source': dict(value=source, count=1), 'target': target,
                              'single': False, 'split': False}}
    sequence = owner.command(command)
    wait([owner, observer], lambda: owner.results.get(sequence) is True
         and abs(owner.you['clothes']['movement']-(1 if remove else 1.2)) < 1e-6)


def save_ack(owner, observer):
    owner.input()
    observer.input()
    owner.saved = False
    sequence = owner.command('Save')
    wait([owner, observer], lambda: owner.saved and owner.results.get(sequence) is True)
    return json.loads(save.read_bytes())


process, log, address = start(660, 'first')
peers = []
try:
    owner, observer = Peer(address), Peer(address)
    peers = [owner, observer]
    wait(peers, lambda: owner.welcome and observer.welcome)
    owner.input()
    # Move the observer out of the course through ordinary backward walking.
    deadline = time.monotonic()+4
    while observer.position[2] < 3.5 and time.monotonic() < deadline:
        observer.input((0, 0, 1), True)
        owner.input()
        for peer in peers:
            peer.read()
        time.sleep(.025)
    assert observer.position[2] >= 3.5
    observer.input()
    base = owner.position[1]
    assert abs(base-(65+1.54875)) < .01
    shoes = flat_jump(owner, observer, base)
    clothing(owner, observer, True)
    bare = flat_jump(owner, observer, base)
    assert shoes-bare > .08
    source = json.loads((Path(__file__).resolve().parents[1]/'tests/fixtures/level24/movement.json').read_bytes())
    f32 = lambda x: struct.unpack('<f', struct.pack('<f', x))[0]
    expected = lambda name: f32(max(f['position'][1] for c in source['cases'] if c['name'] == name for f in c['frames'])+f32(1.77*.875))
    assert abs(shoes-expected('starter-flat-jump')) < .00003
    assert abs(bare-expected('bare-flat-jump')) < .00003
    clothing(owner, observer, False)
    drive(owner, observer, lambda: owner.position[0] >= 1.745, axes=(1, 0, 0))
    blocked = time.monotonic()
    drive(owner, observer, lambda: time.monotonic()-blocked > .5, axes=(1, 0, 0))
    assert abs(owner.position[0]-1.75) < .00003 and abs(owner.position[1]-base) < .01
    drive(owner, observer, lambda: owner.position[1] > base+.1, axes=(1, 0, 0), jump=True)
    drive(owner, observer, lambda: owner.position[0] > 3.5, axes=(1, 0, 0))
    drive(owner, observer, lambda: abs(owner.position[1]-(base+1)) < .01)
    saved = save_ack(owner, observer)
    before = owner.position.copy()
    identity = owner.you['id']
    wait(peers, lambda: any(v['id'] == identity and v['position'] == before for v in observer.view['others']))
    tokens = [peer.welcome['token'] for peer in peers]
    for peer in peers:
        peer.close()
    peers = []
    process.wait(timeout=25)
    assert process.returncode == 0
    log.close()
    process, log, address = start(240, 'resumed')
    owner, observer = Peer(address, tokens[0]), Peer(address, tokens[1])
    peers = [owner, observer]
    wait(peers, lambda: owner.welcome and observer.welcome)
    assert owner.you['id'] == identity and owner.position == before
    assert owner.you['clothes'] == saved['players'][str(identity)]['view']['clothes']
    assert saved['players'][str(identity)]['body']['profile']['walk'] == 3.1
    drive(owner, observer, lambda: owner.position[0] > before[0]+.5, axes=(1, 0, 0))
    resumed = save_ack(owner, observer)
    assert resumed['players'][str(identity)]['body']['profile']['walk'] == 3.1
    for peer in peers:
        peer.close()
    peers = []
    process.wait(timeout=12)
    assert process.returncode == 0
    report = dict(protocol=VERSION, real_server_processes=2, independent_tcp_peers=2,
                  actions='normal Input, ClothingMove, Save only; initial course before Runtime',
                  post_transfer_state_injection=False, shoe_peak_camera_y=shoes,
                  bare_peak_camera_y=bare, source_shoe_peak=expected('starter-flat-jump'),
                  source_bare_peak=expected('bare-flat-jump'), exact_source_peak_tolerance=.00003,
                  normal_unequip_and_equip=True, blocked_at_one_metre=True,
                  climbed_one_metre=True, observer_replica_matches=True,
                  paused_save_and_real_restart=True, restored_pose_and_garments=True,
                  resumed_normal_walk=True, base_walk_profile=3.1,
                  level_and_garments_remain_server_owned=True)
    args.output.write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
    print(json.dumps(report, indent=2))
finally:
    for peer in peers:
        peer.socket.close()
    if process.poll() is None:
        process.terminate()
        process.wait(timeout=5)
    log.close()
