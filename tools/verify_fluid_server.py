"""Swim, float, jump and dive on the visible host using ordinary protocol-10 input only."""
from protocol_version import VERSION
import argparse,json,socket,time,math
from pathlib import Path
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--address',required=True);p.add_argument('--output',default='target/fluid-server-probe.json');p.add_argument('--linger',type=float,default=.2);args=p.parse_args()
host,port=args.address.rsplit(':',1);s=socket.create_connection((host,int(port)),timeout=4);s.settimeout(.02)
buf=b'';you=None;tick=0;seq=0;others=[];creatures=[];gaps=[]
def send(m):
    raw=json.dumps(m,separators=(',',':')).encode();s.sendall(len(raw).to_bytes(4,'little')+raw)
def receive():
    global buf,you,tick,others,creatures
    try:
        raw=s.recv(65536)
        if not raw:raise RuntimeError('Server disconnected')
        buf+=raw
    except socket.timeout:pass
    while len(buf)>=4:
        size=int.from_bytes(buf[:4],'little')
        if len(buf)<size+4:break
        msg=json.loads(buf[4:4+size]);buf=buf[4+size:]
        if 'Welcome' in msg:
            w=msg['Welcome'];assert w['version']==VERSION and w['flat'] and w['survival'] and w['seed']==42;you=w['you'];tick=w['tick']
        elif 'Snapshot' in msg:
            snap=msg['Snapshot'];you=snap['you'];tick=snap['tick'];others=snap['others'];creatures=snap['creatures']
            if others:gaps.append(you['position'][1])
        elif 'Error' in msg:raise RuntimeError(msg['Error'])
def command(x=0., z=0., pitch=0., jump=False):
    global seq
    seq += 1
    send({'Command': {'sequence': seq, 'tick': tick, 'intent': {'Input': {'axes': [x, 0., z], 'yaw': 0., 'pitch': pitch, 'jump': jump, 'toggle_flight': False, 'toggle_crouch': False, 'dig': False, 'use_item': False, 'selected': 0, 'target': None, 'active': True}}}})

def hold(seconds, x=0., z=0., pitch=0., jump=False):
    end = time.monotonic() + seconds
    first = True
    while time.monotonic() < end:
        command(x, z, pitch, jump and first)
        first = False
        until = min(end, time.monotonic() + .05)
        while time.monotonic() < until:
            receive()

send({'Hello': {'version': 13, 'name': 'FluidProbe', 'token': None}})
end = time.monotonic() + 5
while you is None and time.monotonic() < end:
    receive()
assert you is not None
start = you['position'][:]
hold(3.1, x=1.)
hold(3.)
floating = you['position'][:]
assert 69. < floating[1] < 69.8, floating
assert -.5 < floating[0] < 8.5, floating
hold(.25, jump=True)
jumped = you['position'][:]
assert jumped[1] > floating[1] + .3, (floating, jumped)
hold(4., z=-1., pitch=-1.1)
dived = you['position'][:]
air = you['air']
assert dived[1] < 68. and air < .98, (dived, air)
hold(4., z=-1., pitch=1.1)
resurfaced = you['position'][:]
assert resurfaced[1] > dived[1] + 1. and you['air'] == 1., (dived, resurfaced, you['air'])
report = dict(protocol=VERSION, inputs_only=True, transport='external TCP -> visible host ServerApp', start=start, floating=floating, jumped=jumped, dived=dived, submerged_air=air, resurfaced=resurfaced, surface_air=you['air'])
Path(args.output).write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
print(json.dumps(report), flush=True)
hold(args.linger)
send('Goodbye')
s.close()
