"""Edit a flat creative acceptance world using only the public TCP intent protocol."""
import argparse,socket,json,time,math
parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument('--address',required=True)
parser.add_argument('--output',default='target/multiplayer-external-probe.json')
parser.add_argument('--seed',type=int,default=43)
args=parser.parse_args()
host,port=args.address.rsplit(':',1)
from pathlib import Path
s=socket.create_connection((host,int(port)),timeout=3);s.settimeout(.03)
buf=b'';tick=0;seq=0;you=None;chunks={};results={}
def send(m):
 b=json.dumps(m,separators=(',',':')).encode();s.sendall(len(b).to_bytes(4,'little')+b)
def read():
 global buf,tick,you
 try: buf+=s.recv(65536)
 except socket.timeout: pass
 while len(buf)>=4:
  n=int.from_bytes(buf[:4],'little')
  if len(buf)<4+n: break
  m=json.loads(buf[4:4+n]);buf=buf[4+n:]
  if 'Welcome' in m: you=m['Welcome']['you'];tick=m['Welcome']['tick'];assert m['Welcome']['flat'] and not m['Welcome']['survival'] and m['Welcome']['seed']==args.seed
  if 'Snapshot' in m: you=m['Snapshot']['you'];tick=m['Snapshot']['tick']
  if 'Chunk' in m: chunks[tuple(m['Chunk']['key'])]=m['Chunk']
  if 'Result' in m: results[m['Result']['sequence']]=m['Result']['accepted']
def command(inp):
 global seq
 seq+=1;send({'Command':{'sequence':seq,'tick':tick,'intent':{'Input':inp}}})
def inp(axes=[0,0,0],use=False,target=None):
 return {'axes':axes,'yaw':0.,'pitch':-.8,'jump':False,'toggle_flight':False,'toggle_crouch':False,'dig':False,'use_item':use,'selected':2,'active':True,'target':target}
send({'Hello':{'version':13,'name':'Probe','token':None}})
end=time.time()+3
while you is None and time.time()<end: read()
assert you is not None
command(inp())
end=time.time()+3
while you['acknowledged']<seq and time.time()<end:read()
assert you['acknowledged']==seq
# Creative now starts with the original empty toolbar. Select a real catalog source.
catalog=json.loads((Path(__file__).resolve().parents[1]/'src/data/creative24.json').read_bytes())
stone=next(i+26 for i,e in enumerate(catalog['entries']) if e['value']==3)
seq+=1
send({'Command':{'sequence':seq,'tick':tick,'intent':{'CreativeMove':{'from':stone,'to':2,'source':{'value':3,'count':9999},'target':{'value':0,'count':0},'single':False,'split':False}}}})
end=time.time()+3
while (you['acknowledged']<seq or you['inventory']['slots'][2]['value']!=3) and time.time()<end:read()
assert you['inventory']['slots'][2]['value']==3
start=you['position'][:]
for i in range(16):
 command(inp([1,0,0]));end=time.time()+.1
 while time.time()<end: read()
command(inp());end=time.time()+.15
while time.time()<end:read()
position=you['position'][:];p=[math.floor(position[0]),64,math.floor(position[2]-(position[1]-65)/math.tan(.8))];k=(p[0]//16,p[2]//16)
assert k in chunks
chunk=chunks[k];index=p[1]+256*((p[0]&15)+16*(p[2]&15));at=0;value=None
for count,v in chunk['runs']:
 if at<=index<at+count:value=v;break
 at+=count
assert value==8,(position,p,value)
command(inp(use=True,target={'cell':p,'value':value,'revision':chunk['revision']}));action_seq=seq
end=time.time()+.2
while time.time()<end:read()
command(inp());end=time.time()+.5
while time.time()<end:read()
placed_index=65+256*((p[0]&15)+16*(p[2]&15));at=0;placed=None
for count,v in chunks[k]['runs']:
 if at<=placed_index<at+count:placed=v;break
 at+=count
assert placed==3,(p,placed,results)
report={'transport':'external Python TCP client -> actual headless Bevy ServerApp','start':start,'position_after_inputs':position,'placed_cell':[p[0],65,p[2]],'packed_value':placed,'server_revision':chunks[k]['revision'],'accepted':results.get(action_seq)}
Path(args.output).write_text(json.dumps(report,indent=2),encoding='utf-8');print(json.dumps(report))
send('Goodbye');s.close()
