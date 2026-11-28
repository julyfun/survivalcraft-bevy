"""Independent current-protocol client for the isolated --inventory-course production server."""
from protocol_version import VERSION
import argparse
import json
import socket
import time
from pathlib import Path

p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--address', required=True)
p.add_argument('--save', type=Path, required=True)
p.add_argument('--output', type=Path, default=Path('validation/inventory-server-probe.json'))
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
pickables = []
saved = False


def send(value):
    raw = json.dumps(value, separators=(',', ':')).encode()
    s.sendall(len(raw).to_bytes(4, 'little')+raw)


def receive():
    global buffer, you, tick, pickables, saved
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


send({'Hello': {'version': VERSION, 'name': 'Inventory probe', 'token': owner['token']}})
wait(lambda: you is not None)
seq = you['acknowledged']
command(input_value())
assert len(you['inventory']['slots']) == 26 and you['inventory']['visible'] == 10
assert slot(0) == {'value': 9, 'count': 5} and slot(2) == {'value': 9, 'count': 39}
request = move(0, 2)
command(request)
assert slot(0)['count'] == 4 and slot(2)['count'] == 40
before = json.dumps(you['inventory'], sort_keys=True)
command(request, accepted=False)
assert json.dumps(you['inventory'], sort_keys=True) == before
command(move(0, 17, single=True, split=True))
assert slot(0)['count'] == 3 and slot(17) == {'value': 9, 'count': 1}
command(move(1, 0, single=True), accepted=False)
command(move(1, 0))
assert slot(0) == {'value': 3, 'count': 12} and slot(1) == {'value': 9, 'count': 3}
drop = {'Drop': {'slot': 0, 'expected': slot(0)}}
command(drop)
assert slot(0)['count'] == 0
wait(lambda: any(v['value'] == 3 and v['count'] == 12 for v in pickables))
command(drop, accepted=False)
command(input_value(9, True))
wait(lambda: you['selected'] == 9)
assert slot(9)['value'] & 1023 == 29
saved = False
command('Save')
wait(lambda: saved)
stored = json.loads(args.save.read_bytes())
assert stored['players'][str(you['id'])]['view']['inventory'] == you['inventory']
report = {'protocol': VERSION, 'transport': 'independent TCP -> production ServerApp',
          'canonical_slots': 26, 'toolbar_slots': 10, 'merge_partial': True,
          'split_single': True, 'whole_swap': True, 'partial_swap_rejected': True,
          'stale_request_rejected_without_mutation': True, 'Q_drop_single_server_entity': True,
          'replayed_drop_rejected': True, 'tenth_slot_selected_by_input': True,
          'saved_slots_equal_snapshot': True}
args.output.write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
send('Goodbye')
s.close()
print(json.dumps(report, indent=2))
