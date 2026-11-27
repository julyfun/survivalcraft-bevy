"""Two independent TCP peers verify the production server's shared sky clock."""
from protocol_version import VERSION
import argparse
import json
import socket
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--address', required=True)
parser.add_argument('--save', required=True, type=Path)
parser.add_argument('--mode', choices=['session', 'reload'], default='session')
parser.add_argument('--output', type=Path, default=ROOT / 'validation/sky-server-probe.json')
args = parser.parse_args()
save = args.save.resolve()
assert save.is_relative_to(ROOT / 'target') and save.name == 'survival-flat-42.server.json', 'Use an isolated target flat world'
host, port = args.address.rsplit(':', 1)
peers = []


class Peer:
    def __init__(self, name, token=None):
        self.socket = socket.create_connection((host, int(port)), timeout=4)
        self.socket.settimeout(.002)
        self.buffer = b''
        self.view = self.welcome = None
        self.results = {}
        self.saved = False
        self.seq = 0
        self.send({'Hello': dict(version=VERSION, name=name, token=token)})
        peers.append(self)

    def send(self, message):
        raw = json.dumps(message, separators=(',', ':')).encode()
        self.socket.sendall(len(raw).to_bytes(4, 'little') + raw)

    def receive(self):
        try:
            chunk = self.socket.recv(1024 * 1024)
            assert chunk, 'Unexpected peer disconnect'
            self.buffer += chunk
        except socket.timeout:
            pass
        while len(self.buffer) >= 4:
            count = int.from_bytes(self.buffer[:4], 'little')
            assert count <= 2 * 1024 * 1024
            if len(self.buffer) < count + 4:
                break
            message = json.loads(self.buffer[4:count+4])
            self.buffer = self.buffer[count+4:]
            if 'Welcome' in message:
                self.welcome = self.view = message['Welcome']
                assert self.view['version'] == VERSION and self.view['seed'] == 42 and self.view['flat']
                self.seq = self.view['you']['acknowledged']
            elif 'Snapshot' in message:
                self.view = message['Snapshot']
            elif 'Result' in message:
                self.results[message['Result']['sequence']] = message['Result']
            elif 'Saved' in message:
                self.saved = True
            elif 'Error' in message:
                raise RuntimeError(message['Error'])

    def command(self, intent):
        self.seq += 1
        sequence = self.seq
        self.send({'Command': dict(sequence=sequence, tick=self.view['tick'], intent=intent)})
        wait(lambda: sequence in self.results and self.view['you']['acknowledged'] >= sequence)
        assert self.results[sequence]['accepted'], self.results[sequence]

    @staticmethod
    def input(active=False):
        return {'Input': dict(target=None, axes=[0., 0., 0.], yaw=0., pitch=0., jump=False,
                              toggle_flight=False, toggle_crouch=False, dig=False,
                              use_item=False, selected=0, active=active)}


def pump():
    for peer in peers:
        peer.receive()


def wait(predicate, timeout=8):
    deadline = time.monotonic() + timeout
    while not predicate():
        assert time.monotonic() < deadline, 'Sky probe timed out'
        pump()


def run_for(seconds):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        pump()


def active_for(peer, seconds):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        peer.command(peer.input(True))
        run_for(.04)
    peer.command(peer.input())


checks = {}
if args.mode == 'reload':
    stored = json.loads(save.read_bytes())
    actor = next(p for p in stored['players'].values() if p['view']['name'] == 'Sky first')
    first = Peer('Sky first', actor['token'])
    wait(lambda: first.view is not None)
    first.command(first.input())
    second = Peer('Sky late')
    wait(lambda: second.view is not None)
    second.command(second.input())
    run_for(.6)
    checks['actual_server_reload_resets_clock_for_both_peers'] = first.view['game_time'] == second.view['game_time'] == 0
    checks['actual_server_reload_preserves_world_age'] = first.view['elapsed'] == second.view['elapsed'] == stored['elapsed']
else:
    first = Peer('Sky first')
    wait(lambda: first.view is not None)
    first.command(first.input())
    checks['new_server_session_clock_zero'] = first.view['game_time'] == 0
    active_for(first, 1.1)
    clock = first.view['game_time']
    checks['normal_active_input_advances_clock'] = clock > 1
    second = Peer('Sky late')
    wait(lambda: second.welcome is not None)
    checks['late_tcp_welcome_has_existing_shared_clock'] = second.welcome['game_time'] == clock
    second.command(second.input())
    run_for(.6)
    checks['both_inactive_snapshots_share_frozen_clock'] = first.view['game_time'] == second.view['game_time'] == clock
    tick = first.view['tick']
    run_for(.6)
    checks['transport_ticks_advance_without_advancing_clouds'] = first.view['tick'] > tick + 10 and first.view['game_time'] == second.view['game_time'] == clock
    active_for(second, .6)
    run_for(.15)
    checks['late_active_peer_advances_clock_for_both'] = first.view['game_time'] == second.view['game_time'] > clock
    rogue = socket.create_connection((host, int(port)), timeout=3)
    rogue.settimeout(3)
    bad = first.input()
    bad['Input']['game_time'] = 9999
    for message in [{'Hello': dict(version=VERSION, name='Invalid sky clock', token=None)},
                    {'Command': dict(sequence=1, tick=first.view['tick'], intent=bad)}]:
        raw = json.dumps(message).encode()
        rogue.sendall(len(raw).to_bytes(4, 'little') + raw)
    rejected = False
    try:
        while rogue.recv(65536):
            pass
        rejected = True
    except (ConnectionResetError, ConnectionAbortedError):
        rejected = True
    rogue.close()
    checks['forged_client_clock_is_rejected'] = rejected
    first.saved = False
    first.command('Save')
    wait(lambda: first.saved)
    stored = json.loads(save.read_bytes())
    checks['session_clock_is_not_persisted_as_world_age'] = 'game_time' not in stored['calendar'] and stored['elapsed'] == first.view['elapsed']

result = {'protocol': 17, 'production_headless_server_app': True, 'independent_tcp_peers': 2,
          'snapshot_game_time': first.view['game_time'], 'snapshot_elapsed': first.view['elapsed'],
          'saved_elapsed': json.loads(save.read_bytes())['elapsed'],
          'checks': checks, 'scope': 'Real production process and framed TCP messages; no render override or direct server-state mutation. Session mode precedes a separate real server restart for reload mode.'}
args.output.write_text(json.dumps(result, indent=2) + '\n')
print(json.dumps(result, indent=2))
for peer in peers:
    peer.send('Goodbye')
    peer.socket.close()
assert all(checks.values())
