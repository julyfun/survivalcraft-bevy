"""Independent production TCP death, delay, dropped items, restart and respawn."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import time
from server_probe_client import Peer, wait
from protocol_version import VERSION

p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary',type=Path,required=True)
p.add_argument('--save-dir',type=Path,required=True)
p.add_argument('--output',type=Path,default=Path('validation/health-server-probe.json'))
a=p.parse_args();a.save_dir.mkdir(parents=True,exist_ok=True)
save=a.save_dir/'survival-health-course-42.server.json'
assert not save.exists(),'Fresh isolated course required'

def start(suffix,ticks):
    path=a.save_dir/f'server-{suffix}.log';log=path.open('w',encoding='utf8')
    proc=subprocess.Popen([str(a.binary.resolve()),'--server','127.0.0.1:0','--health-course',
        '--server-ticks',str(ticks),'--save-dir',str(a.save_dir.resolve())],stdout=log,stderr=subprocess.STDOUT,
        creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
    deadline=time.monotonic()+12
    while time.monotonic()<deadline:
        text=path.read_text(encoding='utf8');assert proc.poll() is None,text
        match=re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)',text)
        if match:return proc,log,('127.0.0.1',int(match[1]))
        time.sleep(.03)
    raise AssertionError('Health server startup timed out')

def drive(owner,observer,predicate,axes=(0,0,0),timeout=9):
    deadline=time.monotonic()+timeout
    while time.monotonic()<deadline:
        owner.input(axes=axes,active=True);observer.input()
        for peer in (owner,observer):peer.read()
        if predicate():return
        time.sleep(.025)
    raise AssertionError(f'Normal health route timed out: {owner.you}')

def pause_save(owner,observer):
    seq=owner.input();observer.input()
    wait([owner,observer],lambda:owner.results.get(seq) is True and owner.you['acknowledged']>=seq)
    owner.saved=False;seq=owner.command('Save')
    wait([owner,observer],lambda:owner.results.get(seq) is True and owner.saved)
    return json.loads(save.read_text(encoding='utf8'))

def item_counts(state):
    totals={}
    for item in state['pickables']['items']:
        if not item.get('removed',False):totals[str(item['value'])]=totals.get(str(item['value']),0)+item['count']
    return totals

proc,log,address=start('death',600);peers=[]
try:
    initial=json.loads(save.read_text(encoding='utf8'));actor=initial['players']['1']
    owner,observer=Peer(address,actor['token']),Peer(address,initial['players']['2']['token']);peers=[owner,observer]
    wait(peers,lambda:owner.welcome and observer.welcome)
    assert owner.you['level']==10 and owner.you['health']==1
    alive_reject=owner.command('Respawn');wait(peers,lambda:alive_reject in owner.results)
    assert owner.results[alive_reject] is False
    drive(owner,observer,lambda:owner.you['health']==0,axes=(1,0,0))
    death=owner.you.copy();assert death['life']['cause']=='Impact with the ground'
    assert death['level']==5 and not death['life']['respawn_ready']
    assert observer.you['health']==1, 'Observer must remain safely on the initial platform'
    assert all(s['count']==0 for s in death['inventory']['slots'])
    early=owner.command('Respawn');wait(peers,lambda:early in owner.results)
    assert owner.results[early] is False
    forbidden=owner.command({'Drop':{'slot':0,'expected':{'value':9,'count':7}}})
    wait(peers,lambda:forbidden in owner.results);assert owner.results[forbidden] is False
    pos=owner.position.copy();clock=owner.view['game_time']
    drive(owner,observer,lambda:owner.view['game_time']-clock>1.,axes=(1,0,0))
    coast=owner.position[0]-pos[0]
    # Health disables locomotion, while the original Body still coasts under drag.
    settled=owner.position.copy();clock=owner.view['game_time']
    drive(owner,observer,lambda:owner.view['game_time']-clock>1.,axes=(1,0,0))
    assert abs(owner.position[0]-settled[0])<.04,(owner.position,settled)
    drive(owner,observer,lambda:owner.you['life']['respawn_ready'])
    first=pause_save(owner,observer);old=first['players']['1'];drops=item_counts(first)
    assert drops.get('9')==7 and drops.get('3')==4,drops
    assert all(count==1 for value,count in drops.items() if int(value)&1023==203),drops
    wait(peers,lambda:any(v['id']==1 and v['health']==0 and v['life']['cause']==death['life']['cause'] for v in observer.view['others']))
    tokens=[x.welcome['token'] for x in peers]
    for x in peers:x.close()
    peers=[];proc.wait(timeout=25);assert proc.returncode==0;log.close()
    proc,log,address=start('respawn',300)
    owner,observer=Peer(address,tokens[0]),Peer(address,tokens[1]);peers=[owner,observer]
    wait(peers,lambda:owner.welcome and observer.welcome)
    assert owner.you['health']==0 and owner.you['level']==5
    assert owner.you['life']['respawn_ready']
    after=pause_save(owner,observer)
    assert after['players']['1']['life']==old['life']
    assert item_counts(after)==drops,'Load duplicated death drops'
    assert after['players']['1']['view']['level']==5
    seq=owner.command('Respawn');wait(peers,lambda:owner.results.get(seq) is True and owner.you['health']==1)
    respawn=owner.you.copy();assert respawn['level']==5 and respawn['food']==.9 and respawn['air']==1
    assert all(s['count']==0 for s in respawn['inventory']['slots'])
    assert all(not layer for layer in respawn['clothes']['layers'])
    final=pause_save(owner,observer);assert item_counts(final)==drops
    assert final['players']['1']['token']==old['token']
    for x in peers:x.close()
    peers=[];proc.wait(timeout=15);assert proc.returncode==0
    report=dict(protocol=VERSION,real_production_server_processes=2,independent_tcp_clients=2,
        fresh_course_created_before_runtime=True,post_transfer_state_injection=False,
        actions='normal Input walk/fall/dead movement/pause, Respawn, Drop (rejected while dead), Save',
        fall_cause=death['life']['cause'],level_before=10,level_after_death=5,level_after_restart=5,
        alive_respawn_rejected=True,early_respawn_rejected=True,dead_inventory_request_rejected=True,
        dead_movement_ignored=True,corpse_initial_coasting_distance=coast,death_drops=drops,observer_matches=True,observer_stays_alive=True,
        real_restart_preserves_death_and_items=True,duplicate_drops_on_load=False,
        level_penalty_repeated_on_load=False,respawn_owned_by_server=True,
        respawn_position=respawn['position'],respawn_health=respawn['health'],
        respawn_empty_inventory_and_clothing=True,identity_and_level_preserved=True)
    a.output.write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
finally:
    for x in peers:x.socket.close()
    if proc.poll() is None:proc.terminate();proc.wait(timeout=5)
    log.close()
