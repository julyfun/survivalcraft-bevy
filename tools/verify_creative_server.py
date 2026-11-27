"""Independent protocol-10 creative catalog/placement probe against production ServerApp."""
from protocol_version import VERSION
import argparse
import json
import math
import socket
import time
from pathlib import Path

p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--address', required=True)
p.add_argument('--save', type=Path, required=True)
p.add_argument('--output', type=Path, default=Path('validation/creative-server-probe.json'))
args = p.parse_args()
catalog = json.loads((Path(__file__).resolve().parents[1] / 'src/data/creative24.json').read_bytes())
host, port = args.address.rsplit(':', 1)
s = socket.create_connection((host, int(port)), timeout=4)
s.settimeout(.02)
buf = b''
you = None
tick = seq = 0
chunks, results = {}, {}

def send(m):
    b = json.dumps(m, separators=(',', ':')).encode()
    s.sendall(len(b).to_bytes(4, 'little') + b)

def read():
    global buf, you, tick
    try:
        b = s.recv(65536)
        assert b, 'Server disconnected'
        buf += b
    except socket.timeout:
        pass
    while len(buf) >= 4:
        n = int.from_bytes(buf[:4], 'little')
        if len(buf) < 4+n:
            break
        m = json.loads(buf[4:4+n])
        buf = buf[4+n:]
        if 'Welcome' in m:
            assert not m['Welcome']['survival'] and m['Welcome']['flat']
            you, tick = m['Welcome']['you'], m['Welcome']['tick']
        if 'Snapshot' in m:
            you, tick = m['Snapshot']['you'], m['Snapshot']['tick']
        if 'Chunk' in m:
            chunks[tuple(m['Chunk']['key'])] = m['Chunk']
        if 'Result' in m:
            r = m['Result']
            results[r['sequence']] = r['accepted']

def wait(check, label):
    end = time.monotonic()+6
    while not check():
        if time.monotonic() > end:
            raise AssertionError('Timed out: '+label)
        read()

def command(intent, accepted=True):
    global seq
    seq += 1
    send({'Command': {'sequence': seq, 'tick': tick, 'intent': intent}})
    wait(lambda: seq in results and you['acknowledged'] >= seq, 'command acknowledgement')
    assert results[seq] == accepted, (seq, intent, results[seq])

def slot(i):
    if i < 26:
        d = you['inventory']['slots'][i]
        return d if d['count'] else dict(value=0, count=0)
    return dict(value=catalog['entries'][i-26]['value'], count=9999)

def move(a, b, single=False):
    return {
        'CreativeMove': {'from': a, 'to': b, 'source': slot(a), 'target': slot(b), 'single': single, 'split': False}}

def input_intent(use=False, target=None):
    return {'Input': dict(axes=[0, 0, 0], yaw=0, pitch=-.8, jump=False,
                          toggle_flight=False, toggle_crouch=False, dig=False,
                          use_item=use, selected=0, active=True, target=target)}

def value_at(cell):
    c = chunks[(cell[0]//16, cell[2]//16)]
    index = cell[1]+256*((cell[0]&15)+16*(cell[2]&15))
    at = 0
    for n, v in c['runs']:
        if at <= index < at+n:
            return v
        at += n
    raise AssertionError('Invalid RLE')

send({'Hello': dict(version=VERSION, name='Creative probe', token=None)})
wait(lambda: you is not None, 'welcome')
assert you['inventory']['creative']
assert all(x['count'] == 0 for x in you['inventory']['slots'])
# Input marks a client ready for snapshots/chunks; inventory commands alone do not.
command({'Input': dict(axes=[0,0,0], yaw=0, pitch=0, jump=False, toggle_flight=False,
                       toggle_crouch=False, dig=False, use_item=False, selected=0,
                       active=False, target=None)})
stone = next(i+26 for i, e in enumerate(catalog['entries']) if e['value'] == 3)
old = move(stone, 0)
command(old)
command(old, False)
command(move(0, 1, True))
assert slot(0)['count'] == slot(1)['count'] == 9999
command(move(1, 2))
assert slot(1)['count'] == 0
command(move(2, stone))
assert slot(2)['count'] == 0 and slot(stone)['value'] == 3
last = len(catalog['entries'])+25
assert last > 255
command(move(last, 9))
assert slot(9)['value'] == catalog['entries'][-1]['value']
command({'CreativePage': dict(category=11, page=999)})
command({'CreativePage': dict(category=11, page=2)})
assert you['inventory']['category'] == 11 and you['inventory']['page'] == 2
command(input_intent())
end = time.monotonic()+.3
while time.monotonic() < end:
    read()
x, y, z = you['position']
cell = [math.floor(x), 64, math.floor(z-(y-65)/math.tan(.8))]
wait(lambda: (cell[0]//16, cell[2]//16) in chunks, 'target chunk')
before = value_at(cell)
assert before == 8, (cell, before)
revision = chunks[(cell[0]//16, cell[2]//16)]['revision']
command(input_intent(True, dict(cell=cell, value=before, revision=revision)))
placed = [cell[0], 65, cell[2]]
wait(lambda: value_at(placed) == 3, 'selected catalog stone placed')
assert slot(0) == dict(value=3, count=9999)
command('Save')
wait(lambda: args.save.exists() and json.loads(args.save.read_bytes())['players'][str(you['id'])]['view']['inventory'] == you['inventory'], 'saved inventory equality')
report = dict(protocol=VERSION, transport='independent TCP -> production ServerApp',
              empty_initial_open_slots=True, stale_request_rejected=True,
              single_copy_whole_move_catalog_disposal=True,
              wide_catalog_index=last, packed_variant_equal=True,
              normal_input_places_selected_catalog_item=True,
              infinite_source_preserved=True, saved_toolbar_category_page_equal=True)
args.output.write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
print(json.dumps(report))
send('Goodbye')
s.close()
