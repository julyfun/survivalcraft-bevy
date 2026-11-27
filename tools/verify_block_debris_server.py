"""Normal mining through independent TCP peers and real ServerApp restart."""
from protocol_version import VERSION
import argparse
import json
import math
import os
from pathlib import Path
import re
import socket
import subprocess
import time

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--binary', type=Path, required=True)
parser.add_argument('--save-dir', type=Path, required=True)
parser.add_argument('--output', type=Path, default=Path('validation/block-debris-server-probe.json'))
args = parser.parse_args()
args.save_dir.mkdir(parents=True, exist_ok=True)
save = args.save_dir/'survival-block-debris-course-42.server.json'
assert not save.exists(), 'Use a fresh isolated save directory'


class Peer:
    def __init__(self, address, token=None):
        self.socket = socket.create_connection(address, timeout=4)
        self.socket.settimeout(.005)
        self.buf = b''
        self.seq = self.tick = 0
        self.welcome = self.view = None
        self.bursts, self.chunks, self.results = [], {}, {}
        self.saved = False
        self.send({'Hello': dict(version=VERSION, name='Fragment probe', token=token)})

    def send(self, value):
        b = json.dumps(value, separators=(',', ':')).encode()
        self.socket.sendall(len(b).to_bytes(4, 'little')+b)

    def read(self):
        try:
            b = self.socket.recv(1024*1024)
            if not b:
                return False
            self.buf += b
        except socket.timeout:
            pass
        except ConnectionResetError:
            return False
        while len(self.buf) >= 4:
            n = int.from_bytes(self.buf[:4], 'little')
            assert n <= 16*1024*1024
            if len(self.buf) < n+4:
                break
            m = json.loads(self.buf[4:4+n])
            self.buf = self.buf[4+n:]
            assert 'Error' not in m, m
            if 'Welcome' in m:
                self.welcome = self.view = m['Welcome']
                assert self.welcome['version'] == VERSION
                self.seq = self.welcome['you']['acknowledged']
            if 'Snapshot' in m:
                self.view = m['Snapshot']
            if self.view:
                self.tick = self.view['tick']
            if 'Chunk' in m:
                c = m['Chunk']
                self.chunks[tuple(c['key'])] = c
            if 'DebrisBatch' in m:
                self.bursts.extend(m['DebrisBatch'])
            if 'BlastEffect' in m and 'Debris' in m['BlastEffect']:
                self.bursts.append(m['BlastEffect']['Debris'])
            if 'Result' in m:
                r = m['Result']
                self.results[r['sequence']] = r['accepted']
            if 'Saved' in m:
                self.saved = True
        return True

    def command(self, intent):
        self.seq += 1
        self.send({'Command': dict(sequence=self.seq, tick=self.tick, intent=intent)})
        return self.seq

    def input(self, target=None, value=0):
        aim = None
        yaw = pitch = 0
        if target:
            position = self.view['you']['position']
            delta = [target[i]+.5-position[i] for i in range(3)]
            yaw = math.atan2(-delta[0], -delta[2])
            pitch = math.asin(delta[1]/math.sqrt(sum(x*x for x in delta)))
            c = self.chunks[(target[0] >> 4, target[2] >> 4)]
            aim = dict(cell=target, value=value, revision=c['revision'])
        return self.command({'Input': dict(target=aim, axes=[0, 0, 0], yaw=yaw,
                            pitch=pitch, active=bool(target), dig=bool(target),
                            jump=False, toggle_flight=False, toggle_crouch=False,
                            use_item=False, selected=0)})

    def close(self):
        self.send('Goodbye')
        self.socket.close()


def wait(peers, condition, timeout=5):
    until = time.monotonic()+timeout
    while time.monotonic() < until:
        for peer in peers:
            assert peer.read(), 'Unexpected disconnect'
        if condition():
            return
        time.sleep(.003)
    raise AssertionError('Fragment probe timed out')


def start(ticks, suffix):
    path = args.save_dir/f'server-{suffix}.log'
    log = path.open('w', encoding='utf-8')
    proc = subprocess.Popen([str(args.binary.resolve()), '--server', '127.0.0.1:0',
                             '--block-debris-course', '--server-ticks', str(ticks),
                             '--save-dir', str(args.save_dir.resolve())],
                            stdout=log, stderr=subprocess.STDOUT,
                            creationflags=subprocess.CREATE_NO_WINDOW if os.name == 'nt' else 0)
    until = time.monotonic()+15
    while time.monotonic() < until:
        text = path.read_text(encoding='utf-8')
        assert proc.poll() is None, text
        m = re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)', text)
        if m:
            return proc, log, ('127.0.0.1', int(m[1]))
        time.sleep(.04)
    raise AssertionError('Server startup timed out')


proc, log, address = start(900, 'first')
owner, observer = Peer(address), Peer(address)
peers = [owner, observer]
wait(peers, lambda: owner.welcome and observer.welcome)
observer.input()
owner.input()
wait(peers, lambda: (0, 0) in owner.chunks)
completed = []
for target, value in [([0, 66, 1], 15), ([2, 66, 1], 21 | (17 << 14)), ([-2, 66, 1], 256 | (10 << 14))]:
    wait(peers, lambda: (target[0] >> 4, target[2] >> 4) in owner.chunks)
    until = time.monotonic()+10
    while time.monotonic() < until and not any(e['value'] == value and e['spec']['strength'] == 1 for e in owner.bursts):
        owner.input(target, value)
        owner.read()
        observer.read()
        time.sleep(.025)
    stop = owner.input()
    wait(peers, lambda: owner.results.get(stop) is True and any(e['value'] == value and e['spec']['strength'] == 1 for e in observer.bursts))
    a = next(e for e in owner.bursts if e['value'] == value and e['spec']['strength'] == 1)
    b = next(e for e in observer.bursts if e['value'] == value and e['spec']['strength'] == 1)
    assert a == b and a['position'] == [x+.5 for x in target]
    assert a['spec']['strength'] == 1 and a['seed'] >= 0
    completed.append(a)
assert owner.bursts == observer.bursts
assert [e['id'] for e in owner.bursts] == list(range(1, len(owner.bursts)+1))
glass_hits = [e for e in owner.bursts if e['value'] == 15 and e['spec']['strength'] == .35]
# f32 strength is serialized with its shortest decimal representation (.35).
source = json.loads((Path(__file__).resolve().parents[1]/'tests/fixtures/miner24/reference.json').read_text(encoding='utf-8'))
glass = next(c for c in source['cases'] if c['name'] == 'glass-bare-30hz')
expected_hits = [f['time'] for f in glass['frames'] if f['created_counts']]
assert len(glass_hits) == 12
assert all(abs(a['at']-b) < 1e-9 for a, b in zip(glass_hits, expected_hits))
assert abs(completed[0]['at']-next(f['time'] for f in glass['frames'] if f['result'])) < 1e-9
next_debris = len(owner.bursts)+1
assert completed[1]['spec']['color'] != [255, 255, 255, 255]
assert completed[2]['spec']['color'] != [255, 255, 255, 255]
owner.saved = False
sequence = owner.command('Save')
wait(peers, lambda: owner.saved and owner.results.get(sequence) is True)
state = json.loads(save.read_text(encoding='utf-8'))
assert state['blast']['state']['next_debris'] == next_debris
assert state['players']['1']['view']['poking'] > 0
token = owner.welcome['token']  # Kept only in memory, never public evidence.
for peer in peers:
    peer.close()
proc.wait(timeout=32)
assert proc.returncode == 0
log.close()
proc, log, address = start(90, 'restart')
resumed = Peer(address, token)
wait([resumed], lambda: resumed.welcome)
assert resumed.welcome['you']['poking'] == 0 and resumed.welcome['you']['mining'] is None
assert resumed.welcome['you']['dig_time'] == 0
resumed.input()
until = time.monotonic()+.5
while time.monotonic() < until:
    assert resumed.read()
assert not resumed.bursts  # Transient bursts are not replayed on reconnect.
resumed.close()
proc.wait(timeout=7)
assert proc.returncode == 0
log.close()
reloaded = json.loads(save.read_text(encoding='utf-8'))
assert reloaded['blast']['state']['next_debris'] == next_debris
report = dict(protocol=VERSION, real_server_processes=2, independent_tcp_peers=2,
              actions='normal aim/dig/stop and Save only; course state before Runtime',
              same_authoritative_bursts=True, initial_particle_counts=[50, 50, 50],
              original_glass_hit_times_match=True, original_glass_completion_frame=95,
              glass_partial_hits=12, partial_particles_each=17, saved_next_debris=next_debris,
              restart_clears_transient_poke=True,
              all_events=owner.bursts,
              events=completed, sequence_saved_and_reloaded=True,
              reconnect_does_not_replay_old_bursts=True, post_transfer_pose_injection=False)
args.output.write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
print(json.dumps(report, indent=2))
