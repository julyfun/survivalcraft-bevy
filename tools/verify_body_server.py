"""Push the visible host player to the wall using ordinary protocol-10 input only."""
from protocol_version import VERSION
import argparse,json,socket,time,math
from pathlib import Path
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--address',required=True);p.add_argument('--output',default='target/body-server-probe.json');p.add_argument('--linger',type=float,default=.2);p.add_argument('--cow',action='store_true');args=p.parse_args()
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
            if others:gaps.append(you['position'][0]-others[0]['position'][0])
        elif 'Error' in msg:raise RuntimeError(msg['Error'])
def command(x=0.,z=0.,yaw=0.):
    global seq
    seq+=1;send({'Command':{'sequence':seq,'tick':tick,'intent':{'Input':{'axes':[x,0.,z],'yaw':yaw,'pitch':-.12,'jump':False,'toggle_flight':False,'toggle_crouch':False,'dig':False,'use_item':False,'selected':0,'active':True,'target':None}}}})
def hold(seconds,x=0.,z=0.,yaw=0.):
    end=time.monotonic()+seconds
    while time.monotonic()<end:
        command(x,z,yaw);until=min(end,time.monotonic()+.05)
        while time.monotonic()<until:receive()
send({'Hello':{'version':13,'name':'BodyProbe','token':None}})
end=time.monotonic()+5
while you is None and time.monotonic()<end:receive()
assert you is not None;hold(.8);assert len(others)==1,others
if not args.cow:
    start_you=you['position'][:];start_host=others[0]['position'][:]
    assert start_you[0]>start_host[0]+.5,(start_you,start_host)
    hold(5.,-1.);hold(.8)
    after_you=you['position'][:];after_host=others[0]['position'][:]
    assert start_host[0]-after_host[0]>1.5,(start_host,after_host)
    assert abs(after_host[0]+1.75)<.003 and abs(after_you[0]+1.25)<.003,(after_host,after_you)
    assert min(gaps)>.4999,min(gaps)
    assert {'Cow','Horse'}<=set(c['model'] for c in creatures),creatures
    report=dict(protocol=VERSION,inputs_only=True,transport='external TCP -> visible host ServerApp',start=dict(probe=start_you,host=start_host),after_push=dict(probe=after_you,host=after_host),minimum_centre_gap=min(gaps),pushed_host_without_host_input=True,stopped_at_wall=True,visible_creatures=[dict(model=c['model'],position=c['position']) for c in creatures])
else:
    end=time.monotonic()+8
    while time.monotonic()<end:
        dx=4.-you['position'][0];dz=4.5-you['position'][2];distance=math.hypot(dx,dz)
        if distance<.03:break
        yaw=math.atan2(-dx,-dz);command(0.,-min(1.,distance*1.2),yaw)
        until=time.monotonic()+.05
        while time.monotonic()<until:receive()
    assert math.hypot(you['position'][0]-4.,you['position'][2]-4.5)<.08,you['position']
    hold(.3)
    before=next(c['position'][:] for c in creatures if c['model']=='Cow')
    hold(5.,0.,-1.,-math.pi/2);hold(.5,0.,0.,-math.pi/2)
    after=next(c['position'][:] for c in creatures if c['model']=='Cow')
    gap=after[0]-you['position'][0]
    assert after[0]-before[0]>1. and gap>=.8999,(before,after,you['position'],gap)
    report=dict(protocol=VERSION,inputs_only=True,transport='external TCP -> visible host ServerApp',cow_before=before,cow_after=after,probe_after=you['position'],centre_gap=gap,pushed_cow_by_normal_input=True,no_penetration=True)
Path(args.output).write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8');print(json.dumps(report),flush=True)
hold(args.linger,yaw=-math.pi/2 if args.cow else 0.);send('Goodbye');s.close()
