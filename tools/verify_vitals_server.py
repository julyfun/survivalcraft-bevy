"""Independent two-TCP physiology test, using ordinary walk/swim/jump inputs."""
from protocol_version import VERSION
import argparse
import json
import socket
import time
from pathlib import Path

p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--address',required=True)
p.add_argument('--save',type=Path,required=True)
p.add_argument('--output',type=Path,default=Path('validation/vitals-server-probe.json'))
a=p.parse_args()
assert a.save.name=='survival-vitals-course-42.server.json','Use isolated --vitals-course'
stored=json.loads(a.save.read_bytes())
owner=stored['players'][str(stored['local_owner'])]
host,port=a.address.rsplit(':',1)

class Peer:
    def __init__(self,token=None):
        self.s=socket.create_connection((host,int(port)),timeout=4)
        self.s.settimeout(.003)
        self.buffer=b'';self.you=None;self.tick=self.seq=0;self.others=[];self.results={};self.notices=[];self.saved=False
        self.send({'Hello':dict(version=VERSION,name='Physiology probe',token=token)})
    def send(self,m):
        raw=json.dumps(m,separators=(',',':')).encode();self.s.sendall(len(raw).to_bytes(4,'little')+raw)
    def receive(self):
        try:
            raw=self.s.recv(1024*1024);assert raw,'Disconnected';self.buffer+=raw
        except socket.timeout:pass
        while len(self.buffer)>=4:
            n=int.from_bytes(self.buffer[:4],'little');assert n<=2*1024*1024
            if len(self.buffer)<n+4:break
            m=json.loads(self.buffer[4:n+4]);self.buffer=self.buffer[n+4:]
            if 'Welcome' in m:
                w=m['Welcome'];assert w['version']==VERSION and w['survival'] and w['flat'] and w['seed']==42
                self.you=w['you'];self.tick=w['tick'];self.seq=self.you['acknowledged']
            elif 'Snapshot' in m:
                s=m['Snapshot'];self.you=s['you'];self.tick=s['tick'];self.others=s['others']
            elif 'Result' in m:
                r=m['Result'];self.results[r['sequence']]=r
            elif 'VitalNotice' in m:self.notices.append(m['VitalNotice']['text'])
            elif 'Saved' in m:self.saved=True
            elif 'Error' in m:raise RuntimeError(m['Error'])
    def command(self,intent):
        self.seq+=1;seq=self.seq;self.send({'Command':dict(sequence=seq,tick=self.tick,intent=intent)})
        wait(lambda:seq in self.results and self.you['acknowledged']>=seq)
        assert self.results[seq]['accepted'],self.results[seq]
    def input(self,dx=0,jump=False,active=True,dz=0):
        return {'Input':dict(axes=[dx,0.,dz],yaw=0.,pitch=-.1,target=None,jump=jump,
                             toggle_flight=False,toggle_crouch=False,dig=False,use_item=False,selected=0,active=active)}
    def close(self):self.send('Goodbye');self.s.close()

first,second=Peer(owner['token']),Peer()
def pump():first.receive();second.receive()
def wait(predicate,timeout=10):
    deadline=time.monotonic()+timeout
    while not predicate():
        assert time.monotonic()<deadline,'Physiology probe timed out'
        pump()
def run_for(seconds,dx=0,jump=False):
    until=time.monotonic()+seconds
    while time.monotonic()<until:
        first.command(first.input(dx,jump))
        short=min(until,time.monotonic()+.1)
        while time.monotonic()<short:pump()

wait(lambda:first.you is not None and second.you is not None)
first.command(first.input(active=False));second.command(second.input(active=False))
# Move the observing player aside through ordinary input before the owner walks.
deadline=time.monotonic()+8
while second.you['position'][2]<2.5:
    assert time.monotonic()<deadline,'Observer could not step aside'
    second.command(second.input(dz=1))
second.command(second.input(active=False))
deadline=time.monotonic()+12
while first.you['position'][0]<.5:
    assert time.monotonic()<deadline,('Did not walk into water',first.you['position'])
    run_for(.15,dx=1)
run_for(5)
wet=first.you['vitals'].copy()
assert wet['wetness']>.8 and wet['temperature']<12 and wet['target']<12,wet
wait(lambda:any(v['id']==first.you['id'] and v['vitals']['wetness']>.8 for v in second.others))
assert 'You are completely wet' in first.notices,first.notices
deadline=time.monotonic()+15
while first.you['position'][0]>-2.8:
    assert time.monotonic()<deadline,('Did not swim/jump out of water',first.you['position'])
    run_for(.15,dx=-1,jump=True)
run_for(1)
after_exit=first.you['vitals']['wetness']
run_for(3)
drying=first.you['vitals'].copy()
assert drying['wetness']<after_exit-.005,(after_exit,drying)
first.command(first.input(active=False))
final=first.you['vitals'].copy()
wait(lambda:any(v['id']==first.you['id'] and v['vitals']==final for v in second.others))
first.saved=False;first.command('Save');wait(lambda:first.saved)
saved=json.loads(a.save.read_bytes())['players'][str(first.you['id'])]
assert saved['vitals']['wetness']==final['wetness']
assert saved['vitals']['temperature']==final['temperature']
assert saved['view']['vitals']==final
report=dict(protocol=VERSION,production_server_app=True,two_tcp_peers=True,
            ordinary_walk_enters_water=True,wet_state=wet,ordinary_swim_jump_leaves_water=True,
            wetness_after_exit=after_exit,drying_state=drying,delayed_wet_notice=True,
            readonly_observer_matches=True,body_vitals_saved=True)
a.output.write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8')
print(json.dumps(report,indent=2));first.close();second.close()
