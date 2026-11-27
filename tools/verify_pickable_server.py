"""Mine, observe a falling drop, walk to collect it and save via normal protocol-10 TCP."""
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
p.add_argument('--output', type=Path, default=Path('validation/pickables-server-probe.json'))
p.add_argument('--linger-before-pickup', type=float, default=0.)
p.add_argument('--linger-after', type=float, default=0.)
args = p.parse_args()
host, port = args.address.rsplit(':', 1)
s = socket.create_connection((host, int(port)), timeout=4)
s.settimeout(.02)
buf = b''
you = None
tick = seq = 0
chunks = {}
items = []
saved = False


def send(value):
    raw = json.dumps(value, separators=(',', ':')).encode()
    s.sendall(len(raw).to_bytes(4, 'little')+raw)


def receive():
    global buf, you, tick, items, saved
    try:
        raw = s.recv(65536)
        if not raw:
            raise RuntimeError('Server disconnected')
        buf += raw
    except socket.timeout:
        pass
    while len(buf) >= 4:
        n = int.from_bytes(buf[:4], 'little')
        assert n <= 2*1024*1024
        if len(buf) < n+4:
            break
        value = json.loads(buf[4:4+n])
        buf = buf[4+n:]
        if 'Welcome' in value:
            w = value['Welcome']
            assert w['version'] == VERSION and w['flat'] and w['survival'] and w['seed'] == 42
            you, tick = w['you'], w['tick']
        elif 'Snapshot' in value:
            snap = value['Snapshot']
            you, tick, items = snap['you'], snap['tick'], snap['pickables']
        elif 'Chunk' in value:
            c = value['Chunk']
            chunks[tuple(c['key'])] = c
        elif 'Saved' in value:
            saved = True
        elif 'Error' in value:
            raise RuntimeError(value['Error'])


def wait(predicate, timeout=5):
    deadline = time.monotonic()+timeout
    while not predicate():
        if time.monotonic() > deadline:
            raise RuntimeError('Independent pickable acceptance timed out')
        receive()


def cell(point):
    c = chunks.get((point[0]//16, point[2]//16))
    if c is None:
        return None
    index = point[1]+256*((point[0] & 15)+16*(point[2] & 15))
    for count, value in c['runs']:
        if index < count:
            return value
        index -= count
    raise RuntimeError('Short replicated chunk')


def command(intent):
    global seq
    seq += 1
    send({'Command': {'sequence': seq, 'tick': tick, 'intent': intent}})
    return seq


def control(point, walk=False, dig=False, target=None):
    dx, dy, dz = [a-b for a, b in zip(point, you['position'])]
    observed = None if target is None else {'cell': target, 'value': cell(target), 'revision': chunks[(target[0]//16, target[2]//16)]['revision']}
    return command({'Input': {'axes': [0., 0., -1. if walk else 0.],
                             'yaw': math.atan2(-dx, -dz), 'pitch': math.atan2(dy, math.hypot(dx, dz)),
                             'jump': False, 'toggle_flight': False, 'toggle_crouch': False,
                             'dig': dig, 'use_item': False, 'selected': 0, 'active': True, 'target': observed}})


def pump_for(seconds, point):
    deadline = time.monotonic()+seconds
    while time.monotonic() < deadline:
        control(point)
        end = time.monotonic()+.05
        while time.monotonic() < end:
            receive()


send({'Hello': {'version': 13, 'name': 'Pickable probe', 'token': None}})
wait(lambda: you is not None)
seq = you['acknowledged']
source = [0, 66, 1]
point = [.5, 66.5, 1.5]
control(point)
wait(lambda: cell(source) is not None and len(items) > 0)
assert cell(source) & 1023 == 9
before = {item['id'] for item in items}
initial_count = inventory_counts(you['inventory']).get('9', 0)
deadline = time.monotonic()+16
while cell(source) & 1023 == 9:
    if time.monotonic() > deadline:
        raise RuntimeError('Ordinary unarmed mining did not finish')
    distance = math.dist(you['position'], point)
    control(point, walk=distance > 4.5, dig=distance <= 4.5, target=source)
    end = time.monotonic()+.05
    while time.monotonic() < end:
        receive()
wait(lambda: any(i['value'] & 1023 == 9 and i['id'] not in before for i in items))
drop = next(i for i in items if i['value'] & 1023 == 9 and i['id'] not in before)
drop_id = drop['id']
observations = [drop['position']]
deadline = time.monotonic()+4
while drop['position'][1] > 65.1:
    if time.monotonic() > deadline:
        raise RuntimeError('Mined drop did not fall to the ground')
    control(point)
    receive()
    drop = next((i for i in items if i['id'] == drop_id), drop)
    observations.append(drop['position'])
assert inventory_counts(you['inventory']).get('9', 0) == initial_count
pump_for(args.linger_before_pickup, point)
deadline = time.monotonic()+7
while inventory_counts(you['inventory']).get('9', 0) == initial_count:
    if time.monotonic() > deadline:
        raise RuntimeError('Normal approach did not collect the mined drop')
    drop = next((i for i in items if i['id'] == drop_id), drop)
    target = drop['position']
    foot_center = [you['position'][0], you['position'][1]-1.54875+.75, you['position'][2]]
    control(target, walk=math.dist(foot_center, target) > 1.2)
    end = time.monotonic()+.05
    while time.monotonic() < end:
        receive()
assert inventory_counts(you['inventory'])['9'] == initial_count+1
control(point)
wait(lambda: all(i['id'] != drop_id for i in items))
saved = False
save_seq = command('Save')
wait(lambda: saved and you['acknowledged'] >= save_seq)
report = {'protocol': 13, 'transport': 'independent TCP -> production ServerApp',
          'normal_mining_inputs': True, 'source_removed': cell(source) == 0,
          'spawned_drop_id': drop_id, 'saw_drop_before_inventory_gain': True,
          'replicated_fall_samples': len(observations), 'first_y': observations[0][1],
          'last_y_before_approach': observations[-1][1], 'normal_walk_collection': True,
          'collected_exactly_one_source_item': True, 'drop_removal_replicated': True,
          'save_acknowledged': True, 'player_after_collection': you['position']}
args.output.parent.mkdir(parents=True, exist_ok=True)
args.output.write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
print(json.dumps(report, indent=2), flush=True)
pump_for(args.linger_after, point)
send('Goodbye')
s.close()
