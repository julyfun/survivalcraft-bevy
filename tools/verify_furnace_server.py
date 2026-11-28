"""Independent current-protocol furnace acceptance against production ServerApp."""
from protocol_version import VERSION
import argparse
import json
import socket
import time
from pathlib import Path

p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--address', required=True)
p.add_argument('--save', type=Path, required=True)
p.add_argument('--output', type=Path, default=Path('validation/furnace-server-probe.json'))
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
furnace = None
pickables = []
saved = False


def send(value):
    raw = json.dumps(value, separators=(',', ':')).encode()
    s.sendall(len(raw).to_bytes(4, 'little')+raw)


def receive():
    global buffer, you, tick, pickables, saved, furnace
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
            furnace = snap['furnace']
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
    table = furnace['furnace']
    size = table['size']
    index = {35:size+1, 36:size+2, 37:size}.get(index, index-26)
    value = table['slots'][index]
    return dict(value) if value['count'] else {'value':0,'count':0}


def transfer(source, target, single=False, split=False):
    return {'ContainerMove': {'bench': furnace['target'] if furnace else None,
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



assert args.save.name == 'survival-furnace-course-42.server.json', 'Use the isolated --furnace-course save'
send({'Hello': {'version':VERSION,'name':'Furnace probe','token':owner['token']}})
wait(lambda:you is not None)
seq=you['acknowledged']
command(input_value())
assert slot(0)==dict(value=249,count=4) and slot(1)==dict(value=22,count=3)
wait(lambda:(0,0) in chunks)
point=[0,65,1]
assert cell(point)&1023==64
use=input_value(0,True)
use['Input'].update(pitch=-.3,use_item=True,target=dict(cell=point,value=cell(point),revision=chunks[(0,0)]['revision']))
command(use)
wait(lambda:furnace is not None)
identity=furnace['target']['identity']
ore=transfer(0,26)
command(ore)
command(ore,accepted=False)
command(transfer(1,37))

def advance(predicate,limit=12):
    end=time.monotonic()+limit
    while not predicate():
        assert time.monotonic()<end, 'Furnace simulation timed out'
        value=input_value(0,True);value['Input']['pitch']=-.3
        command(value)
        time.sleep(.10)
        receive()

advance(lambda:furnace['furnace']['progress']>.2)
assert furnace['furnace']['heat']==2 and container_slot(37)==dict(value=22,count=2)
advance(lambda:container_slot(35)['count']==2,limit=16)
assert furnace['target']['identity']==identity
wait(lambda:cell(point)&1023==65)
request=transfer(35,0)
command(request)
assert slot(0)==dict(value=40,count=2)
command(request,accepted=False)
# Replenish with sand only after withdrawing the still unused iron ore.
command(transfer(26,12))
command(transfer(2,26))
advance(lambda:container_slot(35)['value']==15 and container_slot(35)['count']==1)
command(transfer(35,2))
assert slot(2)==dict(value=15,count=1)
saved=False
command('Save')
wait(lambda:saved)
stored=json.loads(args.save.read_bytes())
f=next(f for pos,f in stored['furnaces'] if pos==point)
normalize=lambda slots:[dict(value=v['value'],count=v['count']) if v['count'] else dict(value=0,count=0) for v in slots]
assert normalize(f['slots'])==normalize(furnace['furnace']['slots']) and 'progress' not in f
assert f['identity']==identity
assert container_slot(37)['count']==1, 'Removing all ore empties the recipe and discards its remaining burn time'
report=dict(protocol=VERSION,transport='independent TCP -> production ServerApp',
    observed_input_opens_furnace=True,iron_and_glass_smelted=True,one_coal_for_two_iron_batches=True,new_coal_after_empty_recipe_discards_remaining_burn=True,
    stale_material_and_result_requests_rejected=True,lit_transition_preserves_identity=True,
    saved_real_slots_and_burn_without_progress=True,output=dict(iron=slot(0),glass=slot(2)))
args.output.write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8')
send('Goodbye');s.close()
print(json.dumps(report,indent=2))
