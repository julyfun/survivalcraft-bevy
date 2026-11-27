"""Two independent TCP players test rain/snow, roofs, campfires and readonly weather."""
from protocol_version import VERSION
import argparse
import json
import socket
import time
from pathlib import Path

p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--address', required=True)
p.add_argument('--save', type=Path, required=True)
p.add_argument('--snow', action='store_true')
p.add_argument('--output', type=Path, default=Path('validation/weather-server-probe-rain.json'))
a = p.parse_args()
assert a.save.name == 'survival-weather-course-42.server.json', 'Use isolated --weather-course'
saved = json.loads(a.save.read_bytes())
owner = saved['players'][str(saved['local_owner'])]
host, port = a.address.rsplit(':', 1)


class Peer:
    def __init__(self, token=None):
        self.s = socket.create_connection((host, int(port)), timeout=4)
        self.s.settimeout(.003)
        self.buffer = b''
        self.you = self.weather = self.environment = None
        self.tick = self.seq = 0
        self.results = {}
        self.chunks = {}
        self.saved = False
        self.send({'Hello': dict(version=VERSION, name='Weather probe', token=token)})

    def send(self, message):
        raw = json.dumps(message, separators=(',', ':')).encode()
        self.s.sendall(len(raw).to_bytes(4, 'little') + raw)

    def receive(self):
        try:
            data = self.s.recv(1024*1024)
            assert data, 'Server disconnected'
            self.buffer += data
        except socket.timeout:
            pass
        while len(self.buffer) >= 4:
            count = int.from_bytes(self.buffer[:4], 'little')
            assert count <= 2*1024*1024
            if len(self.buffer) < count+4:
                break
            message = json.loads(self.buffer[4:count+4])
            self.buffer = self.buffer[count+4:]
            if 'Welcome' in message or 'Snapshot' in message:
                view = message.get('Welcome', message.get('Snapshot'))
                if 'Welcome' in message:
                    assert view['version'] == VERSION and view['flat'] and view['seed'] == 42
                    self.seq = view['you']['acknowledged']
                self.you = view['you']
                self.weather = view['weather']
                self.environment = view['environment']
                self.tick = view['tick']
            elif 'Result' in message:
                reply = message['Result']
                self.results[reply['sequence']] = reply
            elif 'Chunk' in message:
                chunk = message['Chunk']
                self.chunks[tuple(chunk['key'])] = chunk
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
    def input(dx=0, active=True):
        return {'Input': dict(axes=[dx, 0., 0.], yaw=0., pitch=-.12, jump=False,
                              toggle_flight=False, toggle_crouch=False, dig=False,
                              use_item=False, selected=0, target=None, active=active)}

    def cell(self, x, y, z):
        index = y+256*((x & 15)+16*(z & 15))
        for count, value in self.chunks[(x//16, z//16)]['runs']:
            if index < count:
                return value
            index -= count
        raise AssertionError('Short terrain chunk')

    def close(self):
        self.send('Goodbye')
        self.s.close()


first, second = Peer(owner['token']), Peer()


def pump():
    first.receive()
    second.receive()


def wait(predicate, timeout=10):
    until = time.monotonic()+timeout
    while not predicate():
        assert time.monotonic() < until, 'Weather probe timed out'
        pump()


def run_for(seconds, dx=0):
    until = time.monotonic()+seconds
    while time.monotonic() < until:
        first.command(first.input(dx))
        short = min(until, time.monotonic()+.06)
        while time.monotonic() < short:
            pump()


wait(lambda: first.you is not None and second.you is not None)
first.command(first.input(active=False))
second.command(second.input(active=False))
until = time.monotonic()+10
while second.you['position'][0] < 6.3:
    assert time.monotonic() < until, 'Observer could not walk beneath roof'
    second.command(second.input(dx=1))
second.command(second.input(active=False))
# Move the owner onto the open grass after initial spawn collision separation.
until = time.monotonic()+5
while first.you['position'][0] < 1.5:
    assert time.monotonic() < until, 'Owner could not walk onto open grass'
    first.command(first.input(dx=1))
first.command(first.input(active=False))
assert first.you['position'][1] > 66.4
initial_open = first.you['vitals']['wetness']
initial_roof = second.you['vitals']['wetness']
run_for(6.2)
first.command(first.input(active=False))
wait(lambda: first.weather == second.weather)
open_wetness = first.you['vitals']['wetness']
roof_wetness = second.you['vitals']['wetness']
assert first.weather['precipitation'] == 1.
if a.snow:
    assert first.environment['season_temperature'] == -24
    assert open_wetness == roof_wetness == 0., (open_wetness, roof_wetness)
else:
    assert open_wetness > initial_open+.2, (initial_open, open_wetness)
    assert roof_wetness <= initial_roof, (initial_roof, roof_wetness)
wait(lambda: (-1, 0) in first.chunks and (0, 0) in first.chunks)
fire_open, fire_roof = first.cell(-2, 65, 1), first.cell(7, 65, 4)
assert fire_open & 1023 == fire_roof & 1023 == 209
assert 0 < fire_open >> 14 < fire_roof >> 14 == 15, (fire_open, fire_roof)
paused = first.weather.copy()
tick = first.tick
until = time.monotonic()+.7
while time.monotonic() < until:
    pump()
assert first.tick > tick+10 and first.weather == second.weather == paused

until = time.monotonic()+10
while first.you['position'][0] < 6.1:
    assert time.monotonic() < until, 'Owner could not walk into shelter'
    run_for(.12, dx=1)
at_roof = first.you['vitals']['wetness']
run_for(2)
first.command(first.input(active=False))
after_roof = first.you['vitals']['wetness']
assert after_roof < at_roof if not a.snow else after_roof == 0
first.saved = False
first.command('Save')
wait(lambda: first.saved)
stored = json.loads(a.save.read_bytes())
assert stored['weather']['precipitation'] == 1 and stored['weather']['precipitation_end'] is None
assert stored['players'][str(first.you['id'])]['vitals']['wetness'] == after_roof
assert stored['weather']['random']['a'] or stored['weather']['random']['b']
report = dict(protocol=VERSION, production_server_app=True, two_tcp_peers=True,
              kind='snow' if a.snow else 'rain', readonly_equal_weather=True,
              ordinary_walk_observer_under_roof=True, initial_open=initial_open,
              initial_roof=initial_roof, open_wetness=open_wetness, roof_wetness=roof_wetness,
              snow_does_not_wet=a.snow, rain_wets_open_player=not a.snow,
              open_campfire_data=fire_open >> 14, roof_campfire_data=fire_roof >> 14,
              shelter_walk_wetness=at_roof, sheltered_after_two_seconds=after_roof,
              paused_calendar_weather_unchanged=True, manual_infinity_and_rng_saved=True)
a.output.parent.mkdir(parents=True, exist_ok=True)
a.output.write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
print(json.dumps(report, indent=2))
first.close()
second.close()
