"""Independent two-TCP probe of production calendar snapshots, pause and saves."""
from protocol_version import VERSION
import argparse
import json
import socket
import struct
import time
from pathlib import Path

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--address', required=True)
parser.add_argument('--save', type=Path, required=True)
parser.add_argument('--output', type=Path, default=Path('validation/calendar-server-probe.json'))
args = parser.parse_args()
assert args.save.name == 'survival-calendar-course-42.server.json', 'Use the isolated calendar course'
stored = json.loads(args.save.read_bytes())
owner = stored['players'][str(stored['local_owner'])]
host, port = args.address.rsplit(':', 1)


class Peer:
    def __init__(self, token=None):
        self.socket = socket.create_connection((host, int(port)), timeout=4)
        self.socket.settimeout(.003)
        self.buffer = b''
        self.you = self.environment = None
        self.tick = self.seq = 0
        self.results = {}
        self.saved = False
        self.send({'Hello': dict(version=VERSION, name='Calendar probe', token=token)})

    def send(self, message):
        raw = json.dumps(message, separators=(',', ':')).encode()
        self.socket.sendall(len(raw).to_bytes(4, 'little') + raw)

    def receive(self):
        try:
            raw = self.socket.recv(1024 * 1024)
            assert raw, 'Server disconnected'
            self.buffer += raw
        except socket.timeout:
            pass
        while len(self.buffer) >= 4:
            count = int.from_bytes(self.buffer[:4], 'little')
            assert count <= 2 * 1024 * 1024
            if len(self.buffer) < count + 4:
                break
            message = json.loads(self.buffer[4:count+4])
            self.buffer = self.buffer[count+4:]
            if 'Welcome' in message or 'Snapshot' in message:
                view = message.get('Welcome', message.get('Snapshot'))
                if 'Welcome' in message:
                    assert view['version'] == VERSION and view['seed'] == 42 and view['flat']
                    self.seq = view['you']['acknowledged']
                self.you = view['you']
                self.tick = view['tick']
                self.environment = view['environment']
            elif 'Result' in message:
                reply = message['Result']
                self.results[reply['sequence']] = reply
            elif 'Saved' in message:
                self.saved = True
            elif 'Error' in message:
                raise RuntimeError(message['Error'])

    def command(self, intent):
        self.seq += 1
        seq = self.seq
        self.send({'Command': dict(sequence=seq, tick=self.tick, intent=intent)})
        wait(lambda: seq in self.results and self.you['acknowledged'] >= seq)
        assert self.results[seq]['accepted'], self.results[seq]

    @staticmethod
    def input(active=False):
        return {'Input': dict(axes=[0., 0., 0.], yaw=0., pitch=-.12, target=None,
                              jump=False, toggle_flight=False, toggle_crouch=False,
                              dig=False, use_item=False, selected=0, active=active)}

    def close(self):
        self.send('Goodbye')
        self.socket.close()


first, second = Peer(owner['token']), Peer()


def pump():
    first.receive()
    second.receive()


def wait(predicate, timeout=10):
    deadline = time.monotonic() + timeout
    while not predicate():
        assert time.monotonic() < deadline, 'Calendar probe timed out'
        pump()


wait(lambda: first.you is not None and second.you is not None)
first.command(first.input())
second.command(second.input())
wait(lambda: first.environment == second.environment)
initial = first.environment.copy()
assert initial['year'] == .125 and initial['mode'] == 0
until = time.monotonic() + 6.2
while time.monotonic() < until:
    first.command(first.input(active=True))
    short = min(until, time.monotonic() + .06)
    while time.monotonic() < short:
        pump()
first.command(first.input())
wait(lambda: first.environment == second.environment)
final = first.environment.copy()
reference = json.loads(Path('tests/fixtures/calendar24/reference.json').read_bytes())
trace = next(t for t in reference['traces'] if t['dt'] < .04 and t['changing'])
original_event = next(f['state']['year'] for f in trace['frames'] if f['state']['year'] > .125)
f32 = lambda value: struct.pack('<f', value)
assert f32(final['year']) == f32(original_event), (initial, final, original_event)
assert final['day'] > initial['day'] and final['time_of_day'] > initial['time_of_day']
paused_ticks = first.tick
until = time.monotonic() + .8
while time.monotonic() < until:
    pump()
assert first.tick > paused_ticks + 10
assert first.environment == second.environment == final, 'Pause advanced the calendar'

# An otherwise valid Input with a forged calendar must fail wire decoding.
rogue = socket.create_connection((host, int(port)), timeout=3)
rogue.settimeout(3)
bad = first.input()
bad['Input']['environment'] = dict(year=.625, mode=2)
for message in [{'Hello': dict(version=VERSION, name='Invalid calendar input', token=None)},
                {'Command': dict(sequence=1, tick=first.tick, intent=bad)}]:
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
assert rejected, 'Forged calendar input was not disconnected'
first.saved = False
first.command('Save')
wait(lambda: first.saved)
saved = json.loads(args.save.read_bytes())
assert f32(saved['calendar']['year']) == f32(final['year'])
assert saved['calendar']['mode'] == 0 and saved['calendar']['year_days'] == 24
assert 'game_time' not in saved['calendar'] and 'starts' not in saved['calendar']
assert first.environment == second.environment == final
report = dict(protocol=VERSION, production_server_app=True, two_tcp_peers=True,
              initial=initial, final=final, original_five_second_event=True,
              readonly_equal_snapshots=True, paused_transport_ticks=first.tick-paused_ticks,
              paused_calendar_unchanged=True, forged_calendar_disconnected=rejected,
              persistent_year_matches=True, load_rebuild_fields_not_serialized=True)
args.output.parent.mkdir(parents=True, exist_ok=True)
args.output.write_text(json.dumps(report, indent=2) + '\n', encoding='utf-8')
print(json.dumps(report, indent=2))
first.close()
second.close()
