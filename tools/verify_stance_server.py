"""Run the isolated --stance-course using protocol-10 TCP input intents only."""
from protocol_version import VERSION
import argparse,json,socket,time
from pathlib import Path
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--address',required=True);p.add_argument('--output',default='target/stance-server-probe.json');p.add_argument('--linger',type=float,default=.2);args=p.parse_args()
host,port=args.address.rsplit(':',1);s=socket.create_connection((host,int(port)),timeout=4);s.settimeout(.02)
buf=b'';you=None;tick=0;seq=0;chunks={};EYE=.875*1.77
def send(m):
    raw=json.dumps(m,separators=(',',':')).encode();s.sendall(len(raw).to_bytes(4,'little')+raw)
def receive():
    global buf,you,tick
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
        elif 'Snapshot' in msg:you=msg['Snapshot']['you'];tick=msg['Snapshot']['tick']
        elif 'Chunk' in msg:chunks[tuple(msg['Chunk']['key'])]=msg['Chunk']
        elif 'Error' in msg:raise RuntimeError(msg['Error'])
def command(x=0.,toggle=False):
    global seq
    seq+=1;send({'Command':{'sequence':seq,'tick':tick,'intent':{'Input':{'axes':[x,0.,0.],'yaw':0.,'pitch':-.12,'jump':False,'toggle_flight':False,'toggle_crouch':toggle,'dig':False,'use_item':False,'selected':0,'active':True,'target':None}}}})
def hold(seconds,x=0.):
    end=time.monotonic()+seconds
    while time.monotonic()<end:
        command(x);until=min(end,time.monotonic()+.05)
        while time.monotonic()<until:receive()
def snapshot():return dict(position=you['position'][:],crouch=you['crouch'])
def feet():return you['position'][1]-(.45*EYE if you['crouch']==1. else EYE)
send({'Hello':{'version':13,'name':'StanceProbe','token':None}})
end=time.monotonic()+5
while you is None and time.monotonic()<end:receive()
assert you is not None
hold(1.)
# A resumed or additional peer can be on top of the roof: walk off to the starting side.
end=time.monotonic()+5
while (you['position'][0]>2.6 or abs(feet()-65.)>.01) and time.monotonic()<end:hold(.1,-1.)
hold(.8);hold(1.2,1.)
blocked=snapshot();assert abs(blocked['position'][0]-2.75)<.002 and blocked['crouch']==0.,blocked
command(0.,True);hold(1.6,1.)
inside=snapshot();assert 3.<inside['position'][0]<10. and inside['crouch']==1. and abs(feet()-65.)<.002,inside
command(0.,True);hold(.8)
refused=snapshot();assert refused['crouch']==1. and abs(feet()-65.)<.002,refused
end=time.monotonic()+8
while you['position'][0]<11.3 and time.monotonic()<end:hold(.05,1.)
hold(.4);command(0.,True);hold(.8)
stood=snapshot();assert stood['crouch']==0. and abs(feet()-65.)<.002,stood
command(0.,True);hold(.8);hold(2.,1.)
ledge=snapshot();assert abs(ledge['position'][0]-13.17)<.003 and abs(feet()-65.)<.002,ledge
report=dict(protocol=VERSION,inputs_only=True,transport='external TCP -> visible host ServerApp',standing_blocked=blocked,tunnel_crouched=inside,stand_under_roof_refused=refused,stood_after_exit=stood,ledge_guard=ledge)
Path(args.output).write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8');print(json.dumps(report))
hold(args.linger);send('Goodbye');s.close()
