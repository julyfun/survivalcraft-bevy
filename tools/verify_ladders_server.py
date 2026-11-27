"""Authoritative ladder ascent, saved mid-climb restart, jump and landing."""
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
parser.add_argument('--output', type=Path, default=Path('validation/ladders-server-probe.json'))
args = parser.parse_args()
args.save_dir.mkdir(parents=True, exist_ok=True)
save = args.save_dir/'survival-ladders-course-42.server.json'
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
        self.send({'Hello': dict(version=VERSION, name='Ladder probe', token=token)})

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

    def input(self, axes=(0,0,0), active=False, yaw=0, jump=False):
        return self.command({'Input': dict(target=None, axes=axes, yaw=yaw,
                            pitch=0, active=active, dig=False,
                            jump=jump, toggle_flight=False, toggle_crouch=False,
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
    raise AssertionError('Ladder probe timed out')


def start(ticks, suffix):
    path = args.save_dir/f'server-{suffix}.log'
    log = path.open('w', encoding='utf-8')
    proc = subprocess.Popen([str(args.binary.resolve()), '--server', '127.0.0.1:0',
                             '--ladders-course', '--server-ticks', str(ticks),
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


def drive(owner,observer,condition,axes,yaw=0,timeout=10):
    until=time.monotonic()+timeout
    while time.monotonic()<until and not condition():
        owner.input(axes,True,yaw);observer.input()
        for peer in (owner,observer):assert peer.read()
        time.sleep(.025)
    assert condition(),'Normal ladder input route timed out'

def stop(owner,observer,coast=.3):
    until=time.monotonic()+coast
    while time.monotonic()<until:
        owner.input((0,0,0),True);observer.input()
        for peer in (owner,observer):assert peer.read()
        time.sleep(.025)
    seq=owner.input()
    wait([owner,observer],lambda:owner.results.get(seq) is True)
    wait([owner,observer],lambda:len(owner.sounds)==len(observer.sounds))

def save_ack(owner,observer):
    owner.saved=False;seq=owner.command('Save')
    wait([owner,observer],lambda:owner.saved and owner.results.get(seq) is True)
    data=json.loads(save.read_bytes());assert all(not a.get('body') or 'motion' not in a['body'] for a in data['players'].values())
    return data

proc,log,address=start(600,'first')
peers=[]
try:
    owner,observer=Peer(address),Peer(address);peers=[owner,observer]
    wait(peers,lambda:owner.welcome and observer.welcome)
    observer.input();owner.input()
    base=owner.view['you']['position'][1]
    drive(owner,observer,lambda:owner.view['you']['position'][1]>base+3,(0,0,-1))
    middle=list(owner.view['you']['position'])
    seq=owner.input();wait(peers,lambda:owner.results.get(seq) is True)
    data=save_ack(owner,observer);state=data['blast']['state']['material_audio']
    middle=list(owner.view['you']['position']);before=dict(state)
    assert any('/WoodenLadder/' in e['name'] for e in owner.sounds)
    first=list(owner.sounds);tokens=[owner.welcome['token'],observer.welcome['token']]
    for peer in peers:peer.close()
    peers=[]
    proc.wait(timeout=22);assert proc.returncode==0;log.close()
    proc,log,address=start(600,'restart')
    owner,observer=Peer(address,tokens[0]),Peer(address,tokens[1]);peers=[owner,observer]
    wait(peers,lambda:owner.welcome and observer.welcome)
    assert owner.welcome['you']['position']==middle
    assert json.loads(save.read_bytes())['blast']['state']['material_audio']==before
    owner.input();observer.input()
    until=time.monotonic()+.3
    while time.monotonic()<until:
        for peer in peers:assert peer.read()
    assert not owner.sounds and not observer.sounds
    drive(owner,observer,lambda:owner.view['you']['position'][1]<base+.5,(0,0,1))
    descended=list(owner.view['you']['position'])
    assert middle[1]-descended[1]>2.4
    drive(owner,observer,lambda:owner.view['you']['position'][1]>base+4.95 and owner.view['you']['position'][2]<-.8,(0,0,-1))
    top=list(owner.view['you']['position']);assert top[1]-base>4.95
    owner.input((0,0,-1),True,math.pi,True);observer.input()
    wait(peers,lambda:owner.view['you']['position'][1]>top[1]+.02)
    drive(owner,observer,lambda:owner.view['you']['position'][1]<base+.05 and owner.view['you']['position'][2]>1,(0,0,-1),math.pi)
    stop(owner,observer)
    assert sum(e['minimum']==4 and e['volume']==1.5 for e in owner.sounds)>=2
    assert owner.sounds[0]['id']==before['next']
    for a,b in zip(owner.sounds,observer.sounds):assert (a['id'],a['name'],a['pitch'],a['position'])==(b['id'],b['name'],b['pitch'],b['position'])
    data=save_ack(owner,observer);state=data['blast']['state']['material_audio'];assert state['next']==owner.sounds[-1]['id']+1
    second=list(owner.sounds);landed=list(owner.view['you']['position'])
    for peer in peers:peer.close()
    peers=[]
    proc.wait(timeout=22);assert proc.returncode==0;log.close()
    report=dict(protocol=VERSION,real_server_processes=2,independent_tcp_peers=2,
        actions='normal W/S, turn, jump and acknowledged Save only; course before Runtime',
        post_transfer_pose_injection=False,original_transient_attachment_not_saved=True,
        restored_mid_climb_position=True,old_sound_events_not_replayed=True,
        cosmetic_rng_retained_before_resume=True,sound_numbering_continues=True,
        ascent_descent_and_top_exit=True,jump_and_landing_footfalls=True,shared_sound_identity=True,
        mid_climb=middle,descended=descended,top=top,landed=landed,saved_next_sound=state['next'],
        first_session=first,resumed_session=second)
    args.output.write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8')
    print(json.dumps({k:v for k,v in report.items() if not k.endswith('_session')},indent=2))
finally:
    for peer in peers:
        try:peer.socket.close()
        except OSError:pass
    if proc.poll() is None:proc.terminate();proc.wait(timeout=5)
    log.close()
