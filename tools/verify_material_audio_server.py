"""Authoritative material impacts through independent TCP peers and real restart."""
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
parser.add_argument('--output', type=Path, default=Path('validation/material-audio-server-probe.json'))
args = parser.parse_args()
args.save_dir.mkdir(parents=True, exist_ok=True)
save = args.save_dir/'survival-material-audio-course-42.server.json'
assert not save.exists(), 'Use a fresh isolated save directory'


class Peer:
    def __init__(self, address, token=None):
        self.socket = socket.create_connection(address, timeout=4)
        self.socket.settimeout(.005)
        self.buf = b''
        self.seq = self.tick = 0
        self.welcome = self.view = None
        self.bursts, self.chunks, self.results = [], {}, {}
        self.sounds = []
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
            if 'MaterialSound' in m:
                self.sounds.append(m['MaterialSound'])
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
                             '--material-audio-course', '--server-ticks', str(ticks),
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


import struct
reference = json.loads((Path(__file__).resolve().parents[1]/'tests/fixtures/materialaudio24/stream.json').read_text(encoding='utf-8'))['calls']
def bits(f): return struct.pack('<f', f)
def rng(d): return d['a'] | (d['b'] << 32)
def check(events, offset):
    for i, e in enumerate(events):
        expected = reference[i+offset]['sound']
        assert e['id'] == i+offset+1
        assert e['name'] == expected['name'] and bits(e['pitch']) == bits(expected['pitch'])
        assert e['pan'] == 0

def mine(owner, observer, target, value):
    peers = [owner, observer]
    wait(peers, lambda: (target[0] >> 4, target[2] >> 4) in owner.chunks)
    until = time.monotonic()+9
    while time.monotonic() < until and not any(e['value'] == value and e['spec']['strength'] == 1 for e in owner.bursts):
        owner.input(target, value)
        assert owner.read() and observer.read()
        time.sleep(.025)
    stop = owner.input()
    wait(peers, lambda: owner.results.get(stop) is True and any(e['value'] == value and e['spec']['strength'] == 1 for e in observer.bursts))
    wait(peers, lambda: len(owner.sounds) == len(owner.bursts) and len(observer.sounds) == len(owner.sounds))
    assert len(owner.sounds) > 0
    assert all(a['name'] == b['name'] and a['pitch'] == b['pitch'] and a['id'] == b['id'] for a,b in zip(owner.sounds, observer.sounds))
    assert [e['volume'] for e in owner.sounds[:-1]] == [.5]*(len(owner.sounds)-1)
    assert owner.sounds[-1]['volume'] == 1
    assert all(e['position'] == target for e in owner.sounds)
    owner.saved = False
    seq = owner.command('Save')
    wait(peers, lambda: owner.saved and owner.results.get(seq) is True)

proc, log, address = start(450, 'first')
owner, observer = Peer(address), Peer(address)
peers = [owner, observer]
wait(peers, lambda: owner.welcome and observer.welcome)
owner.input(); observer.input()
wait(peers, lambda: (0, 0) in owner.chunks)
mine(owner, observer, [0, 66, 1], 15)
assert len(owner.sounds) == 13
check(owner.sounds, 0)
first = list(owner.sounds)
state = json.loads(save.read_text(encoding='utf-8'))['blast']['state']['material_audio']
assert state['next'] == 14 and rng(state['pitch']) == reference[12]['after']['pitch'] and rng(state['clips']) == reference[12]['after']['clips']
tokens = [owner.welcome['token'], observer.welcome['token']]  # Memory only.
for peer in peers: peer.close()
proc.wait(timeout=17); assert proc.returncode == 0; log.close()
proc, log, address = start(360, 'restart')
owner, observer = Peer(address, tokens[0]), Peer(address, tokens[1])
peers = [owner, observer]
wait(peers, lambda: owner.welcome and observer.welcome)
assert owner.welcome['you']['poking'] == owner.welcome['you']['dig_time'] == 0
owner.input(); observer.input()
end = time.monotonic()+.3
while time.monotonic() < end:
    assert owner.read() and observer.read()
assert not owner.sounds and not observer.sounds
mine(owner, observer, [2, 66, 1], 21 | (17 << 14))
check(owner.sounds, 13)
last = 12+len(owner.sounds)
state = json.loads(save.read_text(encoding='utf-8'))['blast']['state']['material_audio']
assert state['next'] == last+2 and rng(state['pitch']) == reference[last]['after']['pitch'] and rng(state['clips']) == reference[last]['after']['clips']
second = list(owner.sounds)
for peer in peers: peer.close()
proc.wait(timeout=14); assert proc.returncode == 0; log.close()
report = dict(protocol=VERSION, real_server_processes=2, independent_tcp_peers=2,
              actions='normal aim/dig/stop and acknowledged Save only; course before Runtime',
              original_clip_and_pitch_stream_matches=True, shared_identity_across_peers=True,
              glass_partial_hits=12, glass_full_break=1, integer_cell_positions=True,
              source_volumes=True, actual_rng_saved_and_resumed=True,
              old_sound_events_not_replayed=True, saved_next_sound=state['next'],
              post_transfer_pose_injection=False, first_session=first, resumed_session=second)
args.output.write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
print(json.dumps(report, indent=2))
