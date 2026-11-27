"""Independent TCP clients against two real headless ServerApp processes.

Course state is constructed by the explicit CLI before Runtime ownership.
After launch this probe sends only normal Input/Save/Hello/Goodbye messages.
"""
from protocol_version import VERSION
import argparse
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import time

p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary', type=Path, required=True)
p.add_argument('--save-dir', type=Path, required=True)
p.add_argument('--output', type=Path, default=Path('validation/lightning-server-probe.json'))
args = p.parse_args()
args.save_dir.mkdir(parents=True, exist_ok=True)
save = args.save_dir / 'survival-lightning-course-42.server.json'
assert not save.exists(), 'Use a fresh isolated save directory'


class Peer:
    def __init__(self, address, token=None, version=VERSION):
        self.s = socket.create_connection(address, timeout=3)
        self.s.settimeout(.005)
        self.buf = b''
        self.seq = self.tick = 0
        self.welcome = self.view = None
        self.events, self.errors, self.results = [], [], {}
        self.saved = False
        self.send({'Hello': dict(version=version, name='Lightning TCP probe', token=token)})

    def send(self, message):
        b = json.dumps(message, separators=(',', ':')).encode()
        self.s.sendall(len(b).to_bytes(4, 'little') + b)

    def receive(self):
        try:
            data = self.s.recv(1024*1024)
            if not data:
                return False
            self.buf += data
        except socket.timeout:
            pass
        except ConnectionResetError:
            return False
        while len(self.buf) >= 4:
            n = int.from_bytes(self.buf[:4], 'little')
            assert n < 16*1024*1024
            if len(self.buf) < n+4:
                break
            m = json.loads(self.buf[4:4+n])
            self.buf = self.buf[4+n:]
            if 'Welcome' in m:
                self.welcome = self.view = m['Welcome']
                assert self.welcome['version'] == VERSION
                self.seq = self.welcome['you']['acknowledged']
            if 'Snapshot' in m:
                self.view = m['Snapshot']
            if self.view:
                self.tick = self.view['tick']
            if 'Lightning' in m:
                self.events.append(m['Lightning'])
            if 'Result' in m:
                r = m['Result']
                self.results[r['sequence']] = r['accepted']
            if 'Error' in m:
                self.errors.append(m['Error'])
            if 'Saved' in m:
                self.saved = True
        return True

    def command(self, intent):
        self.seq += 1
        self.send({'Command': dict(sequence=self.seq, tick=self.tick, intent=intent)})
        return self.seq

    def input(self, active):
        return self.command({'Input': dict(target=None, axes=[0, 0, 0], yaw=0,
                                          pitch=-.12, jump=False, toggle_flight=False,
                                          toggle_crouch=False, dig=False, use_item=False,
                                          selected=0, active=active)})

    def close(self):
        self.send('Goodbye')
        self.s.close()


def wait(peers, condition, seconds=6):
    until = time.monotonic()+seconds
    while time.monotonic() < until:
        for peer in peers:
            peer.receive()
        if condition():
            return
        time.sleep(.003)
    raise AssertionError('Independent lightning probe timed out')


def launch(ticks, suffix):
    log = (args.save_dir / f'server-{suffix}.log').open('w', encoding='utf-8')
    proc = subprocess.Popen([str(args.binary.resolve()), '--server', '127.0.0.1:0',
                             '--lightning-course', '--server-ticks', str(ticks),
                             '--save-dir', str(args.save_dir.resolve())],
                            stdout=log, stderr=subprocess.STDOUT,
                            creationflags=subprocess.CREATE_NO_WINDOW if os.name == 'nt' else 0)
    until = time.monotonic()+15
    while time.monotonic() < until:
        assert proc.poll() is None, (args.save_dir / f'server-{suffix}.log').read_text(encoding='utf-8')
        text = (args.save_dir / f'server-{suffix}.log').read_text(encoding='utf-8')
        match = re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)', text)
        if match:
            return proc, log, ('127.0.0.1', int(match[1]))
        time.sleep(.04)
    raise AssertionError('Server did not start')


proc, log, address = launch(600, 'first')
a, b = Peer(address), Peer(address)
wait([a, b], lambda: a.welcome and b.welcome)
b.input(False)
until = time.monotonic()+16
while not (a.events and b.events) and time.monotonic() < until:
    a.input(True)
    a.receive()
    b.receive()
    time.sleep(.025)
assert len(a.events) == len(b.events) == 1 and a.events == b.events
assert a.events[0]['position'] == [2, 65, 0], a.events[0]
stop = a.input(False)
wait([a, b], lambda: a.results.get(stop) is True and a.view.get('lightning') and
     a.view['lightning'] == b.view.get('lightning') and a.view['game_time'] == b.view['game_time'])
# One extra tick publishes the source post-draw brightness on entry to pause.
time.sleep(.12)
a.receive()
b.receive()
paused = a.view['lightning']
clock, tick = a.view['game_time'], a.tick
until = time.monotonic()+1
while time.monotonic() < until:
    a.input(False)
    a.receive()
    b.receive()
    time.sleep(.03)
assert a.tick > tick+15 and a.view['game_time'] == clock and a.view['lightning'] == paused
assert a.view['lightning'] == b.view['lightning']
assert a.view['you']['lightning_strikes'] == b.view['you']['lightning_strikes'] == 1
late = Peer(address)
wait([a, b, late], lambda: late.welcome)
assert late.welcome['lightning'] == paused and not late.events
late.input(False)
until = time.monotonic()+1.5
while time.monotonic() < until:
    a.input(True)
    for peer in [a, b, late]:
        peer.receive()
    time.sleep(.025)
stop = a.input(False)
wait([a, b, late], lambda: a.results.get(stop) is True and
     all(peer.view.get('lightning') is None for peer in [a, b, late]))
a.saved = False
sequence = a.command('Save')
wait([a, b, late], lambda: a.results.get(sequence) is True and a.saved)
state = json.loads(save.read_text(encoding='utf-8'))
assert state['lightning']['next'] == 2
assert not any(k in state['lightning'] for k in ['active', 'shown', 'last'])
assert {(x,z) for x in range(-5,6) for z in range(-5,6)} <= {tuple(k) for k in state['loaded_chunks']}
token = a.welcome['token']  # Never include credentials in public evidence.
for peer in [a, b, late]:
    peer.close()
proc.wait(timeout=18)
assert proc.returncode == 0
log.close()

proc, log, address = launch(90, 'restart')
resumed = Peer(address, token)
wait([resumed], lambda: resumed.welcome)
assert resumed.welcome['game_time'] == 0 and resumed.welcome['lightning'] is None
assert resumed.welcome['you']['lightning_strikes'] == 1
resumed.input(False)
bad = Peer(address, version=VERSION-1)
wait([resumed, bad], lambda: bad.errors)
assert 'Protocol version mismatch' in bad.errors[0]
bad.s.close()
forgery = Peer(address)
wait([resumed, forgery], lambda: forgery.welcome)
intent = dict(target=None, axes=[0, 0, 0], yaw=0, pitch=0, jump=False,
              toggle_flight=False, toggle_crouch=False, dig=False, use_item=False,
              selected=0, active=False, lightning=dict(position=[0, 65, 0], brightness=1))
forgery.command({'Input': intent})
disconnected = False
until = time.monotonic()+1
while time.monotonic() < until:
    resumed.receive()
    if not forgery.receive():
        disconnected = True
        break
assert disconnected and not resumed.errors and not resumed.events
forgery.s.close()
resumed.close()
proc.wait(timeout=8)
assert proc.returncode == 0
log.close()
reloaded = json.loads(save.read_text(encoding='utf-8'))
assert reloaded['lightning'] == state['lightning']
report = dict(protocol=VERSION, real_server_app_processes=2, independent_tcp_peers=3,
              controlled_initial_state='explicit --lightning-course before Runtime ownership',
              subsequent_actions='normal Input and Save only', position=[2, 65, 0],
              two_peers_same_natural_strike=True, paused_transport_ticks_continue=True,
              paused_game_clock_and_flash_frozen=True, late_join_without_thunder_replay=True,
              authoritative_stats_saved_and_resumed=True, saved_rng_and_next_id=True,
              reload_clears_transient_flash=True, server_decay_replicated=True,
              old_protocol_rejected=True, forged_input_disconnects_only_bad_peer=True,
              loaded_chunks=len(state['loaded_chunks']))
args.output.write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
print(json.dumps(report, indent=2))
