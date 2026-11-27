"""Independent two-client TCP probe against the production headless fire course."""
from protocol_version import VERSION
import argparse
import json
import socket
import time
from pathlib import Path

p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--address',required=True)
p.add_argument('--save',type=Path,required=True)
p.add_argument('--output',type=Path,default=Path('validation/fire-server-probe.json'))
args=p.parse_args()
assert args.save.name=='survival-fire-course-42.server.json','Use the isolated --fire-course save'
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
        self.buffer=b'';self.you=None;self.tick=0;self.seq=0;self.chunks={};self.results={};self.pickables=[];self.saved=False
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
                q=m['Snapshot'];self.you=q['you'];self.tick=q['tick'];self.pickables=q['pickables']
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
def pump():
    first.receive();second.receive()
def wait(predicate,timeout=5):
    end=time.monotonic()+timeout
    while not predicate():
        assert time.monotonic()<end,'Fire probe timed out';pump()
def input_value(active=True):
    return {'Input':dict(active=active,selected=0,axes=[0.,0.,0.],yaw=0.,pitch=-.3,jump=False,toggle_flight=False,toggle_crouch=False,dig=False,use_item=False,target=None)}
wait(lambda:first.you is not None and second.you is not None)
first.command(input_value(False));second.command(input_value(False));wait(lambda:(0,0) in first.chunks and (0,0) in second.chunks)
wood=[0,65,1];table=[1,65,1]
assert first.cell(wood)==9 and first.cell(table)==27
before=first.you['inventory']['slots'][0]['count']
assert first.you['inventory']['slots'][0]['value']==108 and before==8,'Invalid isolated match starter stack'
use=input_value();use['Input'].update(use_item=True,target=dict(cell=wood,value=9,revision=first.chunks[(0,0)]['revision']))
first.command(use)
wait(lambda:first.you['inventory']['slots'][0]['count']==before-1)
wait(lambda:second.cell([0,65,2])&1023==104)
assert second.cell([0,65,2])>>14==4
first.saved=False;first.command('Save');wait(lambda:first.saved)
saved=json.loads(args.save.read_bytes());fire=saved['blast']['state']['fire']
assert any(f is not None for f in fire['slots']) and fire['random']
slot_drop=False;deadline=time.monotonic()+70
while first.cell(wood)!=0 or first.cell(table)!=0 or not slot_drop:
    assert time.monotonic()<deadline,'Burn/spread timeout'
    first.command(input_value());second.command(input_value(False));pump()
    slot_drop |= any(q['value']==249 and q['count']==3 for q in first.pickables)
    time.sleep(.05)
wait(lambda:second.cell(wood)==0 and second.cell(table)==0)
first.saved=False;first.command('Save');wait(lambda:first.saved)
final=json.loads(args.save.read_bytes())
assert not any(pos==table for pos,_ in final['tables'])
assert len(first.you['inventory']['slots'])==26
report=dict(protocol=VERSION,transport='two independent TCP clients -> production ServerApp',ordinary_match_consumed_once=True,packed_fire_mask_replicated=True,source_burn_and_adjacent_container_burn=True,real_slot_drop_observed=True,final_terrain_replicated=True,fire_runtime_saved=True)
args.output.write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8')
first.close();second.close();print(json.dumps(report,indent=2))
