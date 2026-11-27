"""Two independent TCP clients verify the isolated thermal course via ordinary inputs."""
from protocol_version import VERSION
import argparse
import json
import math
import socket
import time
from pathlib import Path

p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--address',required=True)
p.add_argument('--save',required=True,type=Path)
p.add_argument('--output',type=Path,default=Path('validation/thermal-server-probe.json'))
a=p.parse_args()
assert a.save.name=='survival-thermal-course-42.server.json','Use the isolated --thermal-course'
stored=json.loads(a.save.read_bytes())
owner=stored['players'][str(stored['local_owner'])]
host,port=a.address.rsplit(':',1)
class Peer:
    def __init__(self,token=None):
        self.s=socket.create_connection((host,int(port)),timeout=4)
        self.s.settimeout(.004)
        self.buffer=b'';self.you=None;self.tick=0;self.seq=0;self.chunks={};self.results={};self.meters=[];self.saved=False;self.pickables=[]
        self.send({'Hello':dict(version=VERSION,name='Thermal probe',token=token)})
    def send(self,m):
        raw=json.dumps(m,separators=(',',':')).encode()
        self.s.sendall(len(raw).to_bytes(4,'little')+raw)
    def receive(self):
        try:
            raw=self.s.recv(1024*1024)
            assert raw,'Server disconnected'
            self.buffer+=raw
        except socket.timeout:pass
        while len(self.buffer)>=4:
            n=int.from_bytes(self.buffer[:4],'little');assert n<=2*1024*1024
            if len(self.buffer)<n+4:break
            m=json.loads(self.buffer[4:n+4]);self.buffer=self.buffer[n+4:]
            if 'Welcome' in m:
                w=m['Welcome'];assert w['version']==VERSION and w['seed']==42 and w['flat'] and w['survival']
                self.you=w['you'];self.tick=w['tick'];self.seq=self.you['acknowledged']
            elif 'Snapshot' in m:
                q=m['Snapshot'];self.you=q['you'];self.tick=q['tick'];self.meters=q['thermometers'];self.pickables=q['pickables']
            elif 'Chunk' in m:self.chunks[tuple(m['Chunk']['key'])]=m['Chunk']
            elif 'Result' in m:self.results[m['Result']['sequence']]=m['Result']
            elif 'Saved' in m:self.saved=True
            elif 'Error' in m:raise RuntimeError(m['Error'])
    def cell(self,p):
        index=p[1]+256*((p[0]&15)+16*(p[2]&15))
        for count,value in self.chunks[(p[0]//16,p[2]//16)]['runs']:
            if index<count:return value
            index-=count
        raise AssertionError('Short chunk')
    def command(self,intent):
        self.seq+=1;seq=self.seq
        self.send({'Command':dict(sequence=seq,tick=self.tick,intent=intent)})
        wait(lambda:seq in self.results and self.you['acknowledged']>=seq)
        assert self.results[seq]['accepted'],self.results[seq]
    def input(self,dig=False,active=False):
        point=[2,65,0];target=None
        d=[2.5-self.you['position'][0],65.5-self.you['position'][1],.05-self.you['position'][2]]
        if (0,0) in self.chunks:
            target=dict(cell=point,value=self.cell(point),revision=self.chunks[(0,0)]['revision'])
        return {'Input':dict(axes=[0.,0.,0.],yaw=math.atan2(-d[0],-d[2]),pitch=math.atan2(d[1],math.hypot(d[0],d[2])),jump=False,toggle_flight=False,toggle_crouch=False,dig=dig,use_item=False,selected=0,active=active,target=target)}
    def close(self):self.send('Goodbye');self.s.close()
first=Peer(owner['token']);second=Peer()
def pump():first.receive();second.receive()
def wait(predicate,timeout=8):
    end=time.monotonic()+timeout
    while not predicate():
        assert time.monotonic()<end,'Thermal probe timed out'
        pump()
wait(lambda:first.you is not None and second.you is not None)
first.command(first.input());second.command(second.input())
wait(lambda:len(first.meters)==len(second.meters)==2 and (0,0) in first.chunks and (0,0) in second.chunks)
assert first.meters==second.meters
readings={tuple(m['cell']):m['reading'] for m in first.meters}
assert readings[(2,65,0)]>readings[(-2,65,0)]
before=first.meters[:]
# The server must handle the original thin gauge collision box, not a whole cube.
end=time.monotonic()+8
while first.cell([2,65,0])&1023==120:
    assert time.monotonic()<end,('Ordinary digging did not hit thin gauge',first.you)
    first.command(first.input(dig=True,active=True));second.command(second.input())
    until=time.monotonic()+.06
    while time.monotonic()<until:pump()
first.command(first.input())
wait(lambda:len(first.meters)==len(second.meters)==1 and second.cell([2,65,0])==0)
assert all(m['cell']==[-2,65,0] for peer in [first,second] for m in peer.meters)
wait(lambda:any(p['value']&1023==120 for p in first.pickables))
first.saved=False;first.command('Save');wait(lambda:first.saved)
saved=json.loads(a.save.read_bytes())
assert [m['point'] for m in saved['meters']['slots'] if m is not None]==[[-2,65,0]]
assert saved['meters']['index']<=len(saved['meters']['copy'])
report=dict(protocol=VERSION,production_server_app=True,two_tcp_peers=True,initial_readings=before,near_fire_warmer=True,ordinary_input_digs_original_thin_gauge=True,observer_sees_removal=True,physical_gauge_drop=True,server_readings_and_work_list_saved=True)
a.output.parent.mkdir(parents=True,exist_ok=True);a.output.write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8')
print(json.dumps(report,indent=2));first.close();second.close()
