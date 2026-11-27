"""Independent two-client campfire input probe against production ServerApp."""
from protocol_version import VERSION
import argparse
import json
import socket
import time
from pathlib import Path

p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--address',required=True)
p.add_argument('--save',type=Path,required=True)
p.add_argument('--output',type=Path,default=Path('validation/campfire-server-probe.json'))
args=p.parse_args()
assert args.save.name=='survival-campfire-course-42.server.json','Use the isolated --campfire-course save'
end=time.monotonic()+12
while True:
    try:
        stored=json.loads(args.save.read_bytes());owner=stored['players'][str(stored['local_owner'])];break
    except (OSError,ValueError,KeyError):
        assert time.monotonic()<end,'Isolated server save not ready'
        time.sleep(.05)
host,port=args.address.rsplit(':',1)
class Peer:
    def __init__(self,token=None):
        self.s=socket.create_connection((host,int(port)),timeout=4);self.s.settimeout(.004)
        self.buffer=b'';self.you=None;self.tick=0;self.seq=0;self.chunks={};self.results={};self.pickables=[];self.burning=[];self.creatures=[];self.saved=False
        self.send({'Hello':dict(version=VERSION,name='Fire probe',token=token)})
    def send(self,value):
        raw=json.dumps(value,separators=(',',':')).encode();self.s.sendall(len(raw).to_bytes(4,'little')+raw)
    def receive(self):
        try:
            data=self.s.recv(1024*1024)
            assert data,'Server disconnected'
            self.buffer+=data
        except socket.timeout:pass
        while len(self.buffer)>=4:
            n=int.from_bytes(self.buffer[:4],'little');assert n<=2*1024*1024
            if len(self.buffer)<n+4:break
            m=json.loads(self.buffer[4:4+n]);self.buffer=self.buffer[4+n:]
            if 'Welcome' in m:
                w=m['Welcome'];assert w['version']==VERSION and w['flat'] and w['survival'] and w['seed']==42
                self.you=w['you'];self.tick=w['tick'];self.seq=self.you['acknowledged']
            elif 'Snapshot' in m:
                q=m['Snapshot'];self.you=q['you'];self.tick=q['tick'];self.pickables=q['pickables'];self.burning=q['burning'];self.creatures=q['creatures']
            elif 'Chunk' in m:self.chunks[tuple(m['Chunk']['key'])]=m['Chunk']
            elif 'Result' in m:self.results[m['Result']['sequence']]=m['Result']
            elif 'Saved' in m:self.saved=True
            elif 'Error' in m:raise RuntimeError(m['Error'])
    def cell(self,p):
        c=self.chunks[(p[0]//16,p[2]//16)];index=p[1]+256*((p[0]&15)+16*(p[2]&15))
        for count,value in c['runs']:
            if index<count:return value
            index-=count
        raise AssertionError('Short chunk')
    def command(self,intent):
        self.seq+=1;sequence=self.seq;self.send({'Command':dict(sequence=sequence,tick=self.tick,intent=intent)})
        wait(lambda:sequence in self.results and self.you['acknowledged']>=sequence)
        assert self.results[sequence]['accepted'],self.results[sequence]
    def close(self):self.send('Goodbye');self.s.close()
first=Peer(owner['token']);second=Peer()
def pump():first.receive();second.receive()
def wait(predicate,timeout=6):
    end=time.monotonic()+timeout
    while not predicate():
        assert time.monotonic()<end,'Campfire probe timed out'
        pump()
def input_value(slot=0,use=False,active=True):
    import math
    d=[.5-first.you['position'][0],65.15-first.you['position'][1],.5-first.you['position'][2]]
    target=None
    if (0,0) in first.chunks:target=dict(cell=[0,65,0],value=first.cell([0,65,0]),revision=first.chunks[(0,0)]['revision'])
    return {'Input':dict(active=active,selected=slot,axes=[0.,0.,0.],yaw=math.atan2(-d[0],-d[2]),pitch=math.atan2(d[1],math.hypot(d[0],d[2])),jump=False,toggle_flight=False,toggle_crouch=False,dig=False,use_item=use,target=target)}
wait(lambda:first.you is not None and second.you is not None)
first.command(input_value(active=False));second.command(input_value(active=False))
wait(lambda:(0,0) in first.chunks and (0,0) in second.chunks)
assert first.cell([0,65,0])>>14==3
first.command(input_value(use=True))
wait(lambda:first.cell([0,65,0])>>14==7 and second.cell([0,65,0])>>14==7)
assert first.you['inventory']['slots'][0]==dict(value=9,count=15)
first.command(input_value(slot=1,use=True))
wait(lambda:first.cell([0,65,0])>>14==6 and second.cell([0,65,0])>>14==6)
assert first.you['inventory']['slots'][1]==dict(value=85,count=15)
first.saved=False;first.command('Save');wait(lambda:first.saved)
stored=json.loads(args.save.read_bytes());assert stored['blast']['state']['campfire']['index']>=0
assert any(p==[0,65,0] for p in stored['blast']['state']['campfire']['slots'] if p is not None)
report=dict(protocol=VERSION,real_server_app=True,two_tcp_peers=True,normal_wood_input_consumes_once=True,snowball_input_consumes_once=True,observer_sees_both_sizes=True,saved_server_rng_and_decay_index=True)
args.output.parent.mkdir(parents=True,exist_ok=True);args.output.write_text(json.dumps(report,indent=2))
print(json.dumps(report,indent=2));first.close();second.close()
