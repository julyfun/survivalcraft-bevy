"""Open the visible flow-course gate with ordinary input and observe replicated water."""
from protocol_version import VERSION
import argparse
import json
import math
import socket
import time
from pathlib import Path

p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--address', required=True)
p.add_argument('--output', default='target/spread-probe.json')
p.add_argument('--linger', type=float, default=0.)
args = p.parse_args()
host, port = args.address.rsplit(':', 1)
s = socket.create_connection((host, int(port)), timeout=4)
s.settimeout(.02)
buf = b''
you = None
tick = seq = 0
chunks = {}

def send(value):
    raw = json.dumps(value, separators=(',', ':')).encode()
    s.sendall(len(raw).to_bytes(4, 'little') + raw)

def receive():
    global buf, you, tick
    try:
        raw = s.recv(65536)
        if not raw:
            raise RuntimeError('Server disconnected')
        buf += raw
    except socket.timeout:
        pass
    while len(buf) >= 4:
        n = int.from_bytes(buf[:4], 'little')
        if len(buf) < n+4:
            break
        value = json.loads(buf[4:4+n])
        buf = buf[4+n:]
        if 'Welcome' in value:
            w = value['Welcome']
            assert w['version'] == VERSION and w['flat'] and w['seed'] == 42
            you, tick = w['you'], w['tick']
        elif 'Snapshot' in value:
            you, tick = value['Snapshot']['you'], value['Snapshot']['tick']
        elif 'Chunk' in value:
            c = value['Chunk']
            chunks[tuple(c['key'])] = c
        elif 'Error' in value:
            raise RuntimeError(value['Error'])

def cell(p):
    c = chunks.get((p[0]//16, p[2]//16))
    if c is None:
        return None
    index = p[1]+256*((p[0] & 15)+16*(p[2] & 15))
    for n, v in c['runs']:
        if index < n:
            return v
        index -= n
    raise RuntimeError('Invalid replicated chunk')

def command(x=0., z=0., yaw=0., pitch=0., dig=False, target=None, jump=False):
    global seq
    seq += 1
    send({'Command': {'sequence': seq, 'tick': tick, 'intent': {'Input': {
        'axes': [x, 0., z], 'yaw': yaw, 'pitch': pitch, 'dig': dig,
        'jump': jump, 'toggle_flight': False, 'toggle_crouch': False,
        'use_item': False, 'selected': 0, 'active': True, 'target': target}}}})

def cycle(**kwargs):
    command(**kwargs)
    end = time.monotonic()+.05
    while time.monotonic() < end:
        receive()

send({'Hello': {'version': 13, 'name': 'SpreadProbe', 'token': None}})
end = time.monotonic()+5
while you is None and time.monotonic() < end:
    receive()
assert you is not None
jump_max = you['position'][1]
end = time.monotonic()+6
while time.monotonic() < end:
    dx, dz = 1.5-you['position'][0], -8.5-you['position'][2]
    distance = math.hypot(dx, dz)
    if distance < .04 and cell((1, 65, -7)) is not None:
        break
    cycle(z=-min(1., distance*1.5), yaw=math.atan2(-dx, -dz), jump=-.8 < you['position'][0] < 0.)
    jump_max = max(jump_max, you['position'][1])
assert math.hypot(you['position'][0]-1.5, you['position'][2]+8.5) < .1, you
assert jump_max > 67.3, jump_max
gate, downstream = (1, 65, -7), (1, 65, -8)
before = cell(downstream)
assert cell(gate) == 3 and before == 0, (cell(gate), before)
end = time.monotonic()+25
while time.monotonic() < end and cell(gate) == 3:
    dx, dy, dz = 1.5-you['position'][0], 65.5-you['position'][1], -6.5-you['position'][2]
    target = dict(cell=list(gate), value=cell(gate), revision=chunks[(0, -1)]['revision'])
    cycle(yaw=math.atan2(-dx, -dz), pitch=math.atan2(dy, math.hypot(dx, dz)), dig=True, target=target)
assert cell(gate) != 3, ('Normal digging failed to open the gate', you)
end = time.monotonic()+3
while time.monotonic() < end and (cell(downstream) or 0) & 1023 != 18:
    cycle(yaw=math.pi, pitch=-.3)
after = cell(downstream)
assert after & 1023 == 18, after
report = dict(protocol=VERSION, inputs_only=True, transport='external TCP -> visible ServerApp',
              downstream_before=before, downstream_after=after, level=(after >> 14) & 15,
              top=bool((after >> 14) & 16), gate_opened_by_normal_digging=True, jump_max_eye_y=jump_max, crossed_one_metre_wall=True,
              water_propagated_after_gate_opened=True, revision=chunks[(0, -1)]['revision'])
Path(args.output).write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
print(json.dumps(report), flush=True)
end = time.monotonic()+args.linger
while time.monotonic() < end:
    cycle(yaw=math.pi, pitch=-.3)
send('Goodbye')
s.close()
