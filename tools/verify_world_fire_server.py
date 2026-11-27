"""Independent two-client world-fire effect probe against production ServerApp."""
from protocol_version import VERSION
import argparse
import json
import socket
import time
from pathlib import Path

p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--address',required=True)
p.add_argument('--save',type=Path,required=True)
p.add_argument('--output',type=Path,default=Path('validation/worldfire-server-probe.json'))
args=p.parse_args()
assert args.save.name=='survival-world-fire-course-42.server.json','Use the isolated --world-fire-course save'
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
        self.buffer=b'';self.you=None;self.tick=0;self.seq=0;self.chunks={};self.results={};self.pickables=[];self.burning=[];self.creatures=[];self.blasts=[];self.saved=False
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
            elif 'BlastEffect' in m:self.blasts.append(m['BlastEffect'])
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
def wait(predicate,timeout=7):
    end=time.monotonic()+timeout
    while not predicate():
        assert time.monotonic()<end,'World fire probe timed out'
        pump()
def idle(active):return {'Input':dict(active=active,selected=0,axes=[0.,0.,0.],yaw=0.,pitch=-.3,jump=False,toggle_flight=False,toggle_crouch=False,dig=False,use_item=False,target=None)}
wait(lambda:first.you is not None and second.you is not None)
first.command(idle(False));second.command(idle(False));wait(lambda:(-1,0) in first.chunks and (-1,0) in second.chunks)
assert first.cell([-1,65,2])&1023==9
first.command(idle(True))
end=time.monotonic()+6;heartbeat=0
while not all(any('BurntDebris' in b for b in p.blasts) for p in [first,second]):
    assert time.monotonic()<end,'No authoritative burnt debris'
    if time.monotonic()>heartbeat:
        first.command(idle(True));second.command(idle(False));heartbeat=time.monotonic()+.15
    pump()
wait(lambda:first.cell([-1,65,2])==0 and second.cell([-1,65,2])==0)
assert all(first.cell([x,65,0])&1023==65 and second.cell([x,65,0])&1023==65 for x in [-1,2,5])
assert first.cell([-4,65,0])&1023==64
for peer in [first,second]:
    b=next(b['BurntDebris'] for b in peer.blasts if 'BurntDebris' in b)
    assert b['cell']==[-1,65,2] and b['batch']==1
    assert any(b.get('Sound',{}).get('directory')=='Audio/Sizzles' for b in peer.blasts)
first.saved=False;first.command('Save');wait(lambda:first.saved)
stored=json.loads(args.save.read_bytes());assert len(stored['furnaces'])==4
report=dict(protocol=VERSION,production_server_app=True,two_tcp_peers=True,three_furnaces_lit_by_normal_component_ticks=True,cold_furnace_preserved=True,authoritative_wood_burned=True,source_burnt_effect_replicated=True,sizzles_replicated=True,saved_furnace_state=True)
args.output.parent.mkdir(parents=True,exist_ok=True);args.output.write_text(json.dumps(report,indent=2))
print(json.dumps(report,indent=2));first.close();second.close()
