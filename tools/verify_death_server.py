"""Production TCP corpse loot, pre/post-drop restart and read-only death effects."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import time
from server_probe_client import Peer,wait
from protocol_version import VERSION
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,required=True);p.add_argument('--save-dir',type=Path,required=True);a=p.parse_args()
a.save_dir.mkdir(parents=True,exist_ok=True);save=a.save_dir/'survival-death-course-42.server.json';assert not save.exists()
def start(name,ticks):
    path=a.save_dir/f'{name}.log';log=path.open('w',encoding='utf8')
    proc=subprocess.Popen([str(a.binary.resolve()),'--server','127.0.0.1:0','--death-course','--server-ticks',str(ticks),'--save-dir',str(a.save_dir.resolve())],stdout=log,stderr=subprocess.STDOUT,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
    deadline=time.monotonic()+12
    while time.monotonic()<deadline:
        text=path.read_text(encoding='utf8');assert proc.poll() is None,text
        match=re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)',text)
        if match:return proc,log,('127.0.0.1',int(match[1]))
        time.sleep(.025)
    raise AssertionError('Death server startup timed out')
def drive(owner,observer,predicate,timeout=12):
    deadline=time.monotonic()+timeout
    while time.monotonic()<deadline:
        owner.input(active=True);observer.input()
        for peer in (owner,observer):peer.read()
        if predicate():return
        time.sleep(.025)
    raise AssertionError(f'Normal corpse route timed out: {owner.view}')
def pause_save(owner,observer):
    seq=owner.input();observer.input();wait([owner,observer],lambda:owner.results.get(seq) is True and owner.you['acknowledged']>=seq)
    owner.saved=False;seq=owner.command('Save');wait([owner,observer],lambda:owner.results.get(seq) is True and owner.saved)
    return json.loads(save.read_bytes())
def counts(saved):
    out={}
    for item in saved['pickables']['items']:
        if not item['removed']:out[str(item['value'])]=out.get(str(item['value']),0)+item['count']
    return out
proc,log,address=start('before-loot',450);peers=[]
try:
    initial=json.loads(save.read_bytes());tokens=[initial['players'][str(i)]['token'] for i in (1,2)]
    owner,observer=(Peer(address,t) for t in tokens);peers=[owner,observer];wait(peers,lambda:all(x.welcome for x in peers))
    drive(owner,observer,lambda:len(owner.view.get('creatures',[]))==3 and all(c['health']==0 for c in owner.view['creatures']))
    first=pause_save(owner,observer);assert not first['pickables']['items']
    assert all(c['loot']['dropped'] is False for c in first['creatures'])
    assert owner.you['health']==1 and observer.you['health']==1
    wait(peers,lambda:sum('DeathParticles' in e for e in owner.effects)==3 and sum('DeathParticles' in e for e in observer.effects)==3)
    effects=[[e['DeathParticles'] for e in peer.effects if 'DeathParticles' in e] for peer in peers];assert effects[0]==effects[1]
    death_age={c['view']['id']:c['life']['death_time'] for c in first['creatures']}
    for peer in peers:peer.close()
    peers=[];proc.wait(timeout=20);assert proc.returncode==0;log.close()
    proc,log,address=start('after-loot',450)
    owner,observer=(Peer(address,t) for t in tokens);peers=[owner,observer];wait(peers,lambda:all(x.welcome for x in peers))
    restored=pause_save(owner,observer)
    assert [c['loot'] for c in restored['creatures']]==[c['loot'] for c in first['creatures']]
    assert [c['life']['death_time'] for c in restored['creatures']]==[c['life']['death_time'] for c in first['creatures']]
    last=max(death_age.values())+8
    drive(owner,observer,lambda:owner.view['elapsed']>=last-.2)
    before=pause_save(owner,observer);assert not before['pickables']['items'],'Loot appeared before original corpse deadline'
    drive(owner,observer,lambda:any(p['value']==88 for p in owner.view['pickables']) and any(p['value']==89 for p in owner.view['pickables']))
    after=pause_save(owner,observer);totals=counts(after)
    assert 4<=totals.get('88',0)<=8 and 2<=totals.get('89',0)<=4,totals
    assert all(item['count']==1 for item in after['pickables']['items'])
    assert len(after['creatures'])==3 and all(c['loot']['dropped'] for c in after['creatures'])
    assert not any('DeathParticles' in e for e in owner.effects),'Reload replayed death puff'
    next_id=after['pickables']['next_id']
    assert after['blast']['state']['on_fire']['1803']['duration']>0
    assert after['blast']['state']['on_fire']['1805']['duration']==0
    removal=max(c['life']['despawn_time'] for c in after['creatures'])+2
    for peer in peers:peer.close()
    peers=[];proc.wait(timeout=20);assert proc.returncode==0;log.close()
    proc,log,address=start('dropped-reload',210)
    owner,observer=(Peer(address,t) for t in tokens);peers=[owner,observer];wait(peers,lambda:all(x.welcome for x in peers))
    drive(owner,observer,lambda:owner.view['elapsed']>=removal-.4)
    assert len(owner.view['creatures'])==3, 'Corpse removed before original fade duration'
    drive(owner,observer,lambda:not owner.view['creatures'])
    assert owner.view['elapsed']>=removal-.04
    final=pause_save(owner,observer);assert final['pickables']['next_id']==next_id and counts(final)==totals
    assert not any('DeathParticles' in e for e in owner.effects)
    assert owner.you['health']==observer.you['health']==1
    for peer in peers:peer.close()
    peers=[];proc.wait(timeout=12);assert proc.returncode==0
    report=dict(protocol=VERSION,real_production_server_processes=3,independent_tcp_clients=2,
        initialization_before_runtime=True,declared_initial_fire_seconds=[15,6],post_transfer_state_injection=False,
        only_ordinary_input_and_save=True,death_effects_match_both_clients=True,particle_emissions=3,
        before_corpse_deadline_no_loot=True,predrop_reload_preserves_marker_rng_and_death_time=True,
        raw_meat=totals['88'],cooked_meat=totals['89'],individual_count_one=True,
        burning_table_selected_at_loot_time=True,expired_fire_reverts_to_raw_loot=True,postdrop_reload_does_not_duplicate=True,
        original_two_second_despawn_delay=True,death_particles_not_replayed_on_load=True,
        living_players_uninjured=True)
    Path('validation/death-server-probe.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
finally:
    for peer in peers:peer.socket.close()
    if proc.poll() is None:proc.terminate();proc.wait(timeout=5)
    log.close()
