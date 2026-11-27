"""Use an isolated --bucket-course ServerApp via normal protocol-10 TCP inputs."""
from protocol_version import VERSION
import argparse
def inventory_counts(inventory):
    result = {}
    for slot in inventory['slots']:
        if slot['count']:
            key = str(slot['value'])
            result[key] = result.get(key, 0) + slot['count']
    return result

import json
import math
import socket
import time
from pathlib import Path

p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--address', required=True)
p.add_argument('--save', type=Path, required=True, help='Isolated course save, to resume its prepared owner')
p.add_argument('--output', type=Path, default=Path('validation/buckets-server-probe.json'))
args = p.parse_args()
deadline = time.monotonic()+8
while True:
    try:
        stored = json.loads(args.save.read_bytes())
        owner = stored['players'][str(stored['local_owner'])]
        break
    except (OSError, ValueError, KeyError):
        if time.monotonic() > deadline:
            raise
        time.sleep(.05)
host, port = args.address.rsplit(':', 1)
s = socket.create_connection((host, int(port)), timeout=4)
s.settimeout(.025)
buffer = b''
you = None
tick = seq = 0
chunks = {}
saved = False


def send(value):
    raw = json.dumps(value, separators=(',', ':')).encode()
    s.sendall(len(raw).to_bytes(4, 'little')+raw)


def receive():
    global buffer, you, tick, saved
    try:
        raw = s.recv(65536)
        if not raw:
            raise RuntimeError('Server disconnected')
        buffer += raw
    except socket.timeout:
        pass
    while len(buffer) >= 4:
        n = int.from_bytes(buffer[:4], 'little')
        assert n <= 2*1024*1024
        if len(buffer) < n+4:
            break
        value = json.loads(buffer[4:4+n])
        buffer = buffer[4+n:]
        if 'Welcome' in value:
            w = value['Welcome']
            assert w['version'] == VERSION and w['flat'] and w['seed'] == 42
            you, tick = w['you'], w['tick']
        elif 'Snapshot' in value:
            you, tick = value['Snapshot']['you'], value['Snapshot']['tick']
        elif 'Chunk' in value:
            c = value['Chunk']
            chunks[tuple(c['key'])] = c
        elif 'Saved' in value:
            saved = True
        elif 'Error' in value:
            raise RuntimeError(value['Error'])


def wait(predicate):
    deadline = time.monotonic()+5
    while not predicate():
        if time.monotonic() > deadline:
            raise RuntimeError('Bucket server acceptance timed out')
        receive()


def cell(p):
    c = chunks.get((p[0]//16, p[2]//16))
    if c is None:
        return None
    index = p[1]+256*((p[0] & 15)+16*(p[2] & 15))
    for n, value in c['runs']:
        if index < n:
            return value
        index -= n
    raise RuntimeError('Short chunk')


def command(intent):
    global seq
    seq += 1
    send({'Command': {'sequence': seq, 'tick': tick, 'intent': intent}})
    return seq


def input_for(point=None, target=None):
    yaw = pitch = 0.
    if point:
        dx, dy, dz = [a-b for a, b in zip(point, you['position'])]
        yaw, pitch = math.atan2(-dx, -dz), math.atan2(dy, math.hypot(dx, dz))
    observed = None if target is None else {'cell': target, 'value': cell(target), 'revision': chunks[(target[0]//16, target[2]//16)]['revision']}
    return {'Input': {'axes': [0., 0., 0.], 'yaw': yaw, 'pitch': pitch, 'dig': False,
                      'jump': False, 'toggle_flight': False, 'toggle_crouch': False,
                      'use_item': point is not None, 'selected': 0, 'active': point is not None, 'target': observed}}


send({'Hello': {'version': 13, 'name': 'Bucket probe', 'token': owner['token']}})
wait(lambda: you is not None)
seq = you['acknowledged']
command(input_for())
source = [0, 65, -3]
wait(lambda: cell(source) is not None)
assert cell(source) & 1023 == 18 and you['inventory']['slots'][0]['value'] == 90
initial = dict(inventory_counts(you['inventory']))
gather = command(input_for([.5, 65.5, -2.5], source))
wait(lambda: you['acknowledged'] >= gather and you['inventory']['slots'][0]['value'] == 91 and cell(source) == 0)
assert inventory_counts(you['inventory']).get('91', 0) == initial.get('91', 0)+1
assert inventory_counts(you['inventory']).get('90', 0) == initial.get('90', 0)-1
saved = False
save_seq = command('Save')
wait(lambda: saved and you['acknowledged'] >= save_seq)
stored = json.loads(args.save.read_bytes())
assert stored['players'][str(you['id'])]['view']['inventory'] == you['inventory']
assert [source, 0] in stored['edits']
pour = command(input_for([.5, 65., -2.5], [0, 64, -3]))
wait(lambda: you['acknowledged'] >= pour and you['inventory']['slots'][0]['value'] == 90 and cell(source) & 1023 == 18)
assert inventory_counts(you['inventory']) == initial
command(input_for())
send('Goodbye')
s.close()
report = {'protocol': 13, 'production_server_app': True, 'normal_tcp_inputs': True,
          'gather_removed_source': True, 'quick_slot_swapped': True,
          'save_contains_filled_bucket_and_removed_source': True,
          'pour_returned_empty_bucket': True, 'replicated_source_after_pour': cell(source),
          'inventory_cycle_equal': True}
args.output.parent.mkdir(parents=True, exist_ok=True)
args.output.write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
print(json.dumps(report, indent=2))
