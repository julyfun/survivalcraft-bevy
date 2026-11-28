"""Independent current-protocol personal and shared crafting acceptance against production ServerApp."""
from protocol_version import VERSION
import argparse
import json
import socket
import time
from pathlib import Path

p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--address', required=True)
p.add_argument('--save', type=Path, required=True)
p.add_argument('--output', type=Path, default=Path('validation/crafting-server-probe.json'))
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
results = {}
chunks = {}
workbench = None
pickables = []
saved = False


def send(value):
    raw = json.dumps(value, separators=(',', ':')).encode()
    s.sendall(len(raw).to_bytes(4, 'little')+raw)


def receive():
    global buffer, you, tick, pickables, saved, workbench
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
            assert w['version'] == VERSION and w['flat'] and w['survival'] and w['seed'] == 42
            you, tick = w['you'], w['tick']
        elif 'Snapshot' in value:
            snap = value['Snapshot']
            you, tick, pickables = snap['you'], snap['tick'], snap['pickables']
            workbench = snap['workbench']
        elif 'Chunk' in value:
            c=value['Chunk'];chunks[tuple(c['key'])]=c
        elif 'Result' in value:
            result = value['Result']
            results[result['sequence']] = result
        elif 'Saved' in value:
            saved = True
        elif 'Error' in value:
            raise RuntimeError(value['Error'])


def wait(predicate):
    deadline = time.monotonic()+5
    while not predicate():
        if time.monotonic() > deadline:
            raise RuntimeError('Inventory acceptance timed out')
        receive()


def command(intent, accepted=True):
    global seq
    seq += 1
    send({'Command': {'sequence': seq, 'tick': tick, 'intent': intent}})
    wait(lambda: seq in results and you['acknowledged'] >= seq)
    assert results[seq]['accepted'] == accepted, results[seq]


def slot(index):
    value = you['inventory']['slots'][index]
    return dict(value) if value['count'] else {'value': 0, 'count': 0}


def move(source, target, single=False, split=False):
    return {'InventoryMove': {'from': source, 'to': target, 'source': slot(source),
                              'target': slot(target), 'single': single, 'split': split}}


def input_value(selected=0, active=False):
    return {'Input': {'target': None, 'axes': [0., 0., 0.], 'yaw': 0., 'pitch': 0.,
                      'jump': False, 'toggle_flight': False, 'toggle_crouch': False,
                      'dig': False, 'use_item': False, 'selected': selected, 'active': active}}


def container_slot(index):
    if index < 26:
        return slot(index)
    table = workbench['table'] if workbench else you['personal_crafting']
    size = table['size']
    if index == 35:
        index = size*size
    elif index == 36:
        index = size*size+1
    else:
        index = (index-26) % 3 + ((index-26)//3)*size
    value = table['slots'][index]
    return dict(value) if value['count'] else {'value': 0, 'count': 0}


def transfer(source, target, single=False, split=False):
    return {'ContainerMove': {'bench': workbench['target'] if workbench else None,
                             'from': source, 'to': target, 'source': container_slot(source),
                             'target': container_slot(target), 'single': single, 'split': split}}


def cell(point):
    c = chunks[(point[0]//16, point[2]//16)]
    index = point[1]+256*((point[0] & 15)+16*(point[2] & 15))
    for count, value in c['runs']:
        if index < count:
            return value
        index -= count
    raise RuntimeError('Short authoritative chunk')


send({'Hello': {'version': VERSION, 'name': 'Crafting probe', 'token': owner['token']}})
wait(lambda: you is not None)
seq = you['acknowledged']
command(input_value())
assert slot(0) == {'value': 9, 'count': 5}
stage = transfer(0, 26)
command(stage)
assert container_slot(26)['count'] == 5 and container_slot(35) == {'value': 21, 'count': 20}
command(stage, accepted=False)
command(transfer(35, 0, single=True))
assert container_slot(26)['count'] == 5 and slot(0)['count'] == 0
command(transfer(35, 1))
assert slot(1)['count'] == 37 and container_slot(26)['count'] == 5
command(transfer(35, 0))
assert slot(0) == {'value': 21, 'count': 20} and container_slot(26)['count'] == 0
wait(lambda: (0, 0) in chunks)
point = [0, 65, 1]
assert cell(point) & 1023 == 27
use = input_value(0, True)
use['Input'].update(pitch=-.3, use_item=True,
                    target={'cell': point, 'value': cell(point), 'revision': chunks[(0, 0)]['revision']})
command(use)
wait(lambda: workbench is not None)
assert workbench['target']['cell'] == point and workbench['table']['size'] == 3
command(transfer(10, 26))
assert container_slot(26)['count'] == 3 and container_slot(35) == {'value': 21, 'count': 12}
saved = False
command('Save')
wait(lambda: saved)
stored = json.loads(args.save.read_bytes())
table = next(value for position, value in stored['tables'] if position == point)
assert table == workbench['table'] and table['slots'][0]['count'] == 3 and table['slots'][9]['count'] == 12
request = transfer(35, 0)
command(request)
assert slot(0) == {'value': 21, 'count': 32} and container_slot(26)['count'] == 0
command(request, accepted=False)
saved = False
command('Save')
wait(lambda: saved)
stored = json.loads(args.save.read_bytes())
assert stored['players'][str(you['id'])]['view']['inventory'] == you['inventory']
report = {'protocol': VERSION, 'transport': 'independent TCP -> production ServerApp',
          'personal_material_stacks': True, 'output_batch_rounding': True,
          'partial_capacity_does_not_consume': True, 'personal_5_wood_to_20_planks': True,
          'normal_input_opens_workbench': True, 'shared_3_wood_to_12_planks': True,
          'save_materials_and_derived_result_equal_snapshot': True,
          'stale_material_and_output_requests_rejected': True,
          'final_planks': slot(0)['count'], 'saved_inventory_equal_snapshot': True}
args.output.write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
send('Goodbye')
s.close()
print(json.dumps(report, indent=2))
