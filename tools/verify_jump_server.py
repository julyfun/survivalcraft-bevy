"""Exercise the isolated --movement-course through normal TCP input intents only."""
from protocol_version import VERSION
import argparse,json,math,socket,time
from pathlib import Path
parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument('--address',required=True)
parser.add_argument('--output',default='target/jump-server-probe.json')
parser.add_argument('--linger',type=float,default=.2)
args=parser.parse_args();host,port=args.address.rsplit(':',1)
s=socket.create_connection((host,int(port)),timeout=4);s.settimeout(.02)
buf=b'';seq=0;tick=0;you=None;chunks={};heights=[];x_positions=[];EYE=.875*1.77

def send(m):
    b=json.dumps(m,separators=(',',':')).encode();s.sendall(len(b).to_bytes(4,'little')+b)
def receive():
    global buf,tick,you
    try:
        data=s.recv(65536)
        if not data:raise RuntimeError('Server disconnected')
        buf+=data
    except socket.timeout:pass
    while len(buf)>=4:
        size=int.from_bytes(buf[:4],'little')
        if len(buf)<size+4:break
        m=json.loads(buf[4:4+size]);buf=buf[4+size:]
        if 'Welcome' in m:
            w=m['Welcome'];assert w['version']==VERSION and w['flat'] and w['survival'] and w['seed']==42
            you=w['you'];tick=w['tick']
        elif 'Snapshot' in m:
            you=m['Snapshot']['you'];tick=m['Snapshot']['tick']
            heights.append(you['position'][1]-EYE);x_positions.append(you['position'][0])
        elif 'Chunk' in m:chunks[tuple(m['Chunk']['key'])]=m['Chunk']
        elif 'Error' in m:raise RuntimeError(m['Error'])
def command(x=0.,jump=False):
    global seq
    seq+=1
    send({'Command':{'sequence':seq,'tick':tick,'intent':{'Input':{
        'axes':[x,0.,0.],'yaw':0.,'pitch':-.12,'jump':jump,'toggle_flight':False,'toggle_crouch':False,
        'dig':False,'use_item':False,'selected':0,'active':True,'target':None}}}})
def hold(seconds,x=0.):
    end=time.monotonic()+seconds
    while time.monotonic()<end:
        command(x);until=min(end,time.monotonic()+.05)
        while time.monotonic()<until:receive()
def value(p):
    c=chunks[(p[0]//16,p[2]//16)];index=p[1]+256*((p[0]&15)+16*(p[2]&15));offset=0
    for length,v in c['runs']:
        if offset<=index<offset+length:return v
        offset+=length

send({'Hello':{'version':13,'name':'JumpProbe','token':None}})
end=time.monotonic()+5
while you is None and time.monotonic()<end:receive()
assert you is not None
hold(.3)
assert value([2,65,0])==3 and value([0,64,0])==3,'Expected the isolated movement course'
# Secondary safe spawn can be on the platform; walk off it using legal input.
end=time.monotonic()+4
while you['position'][0]>1.0 and time.monotonic()<end:hold(.05,-1.)
hold(.8)
assert abs(you['position'][1]-EYE-65.)<.002,'Failed to return to the ground'
hold(1.4,1.)
blocked=you['position'][:]
assert blocked[0]<=1.751 and abs(blocked[1]-EYE-65.)<.002,'Walk bypassed the one-metre wall'
heights.clear();x_positions.clear()
command(1.,True)
end=time.monotonic()+3
while you['position'][0]<3.5 and time.monotonic()<end:hold(.05,1.)
hold(1.)
landed=you['position'][:]
assert landed[0]>=2.25 and abs(landed[1]-EYE-66.)<.002,('Did not land on platform',landed)
report={'protocol':13,'transport':'external TCP client -> visible host ServerApp',
        'without_jump':{'position':blocked,'feet_y':blocked[1]-EYE,'blocked':True},
        'after_jump':{'position':landed,'feet_y':landed[1]-EYE,'climbed_one_metre':True},
        'maximum_feet_y':max(heights),'inputs_only':True}
Path(args.output).write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8')
print(json.dumps(report))
# Keep the successful pose briefly for screenshot capture, then disconnect normally.
hold(args.linger)
send('Goodbye');s.close()
