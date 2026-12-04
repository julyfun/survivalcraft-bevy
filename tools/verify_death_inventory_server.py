"""Production dedicated servers: both player inventory families, source death order, save/reload and baseline regression reproduction."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import time
from server_probe_client import Peer
from protocol_version import SAVE_VERSION, VERSION

ROOT = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary', type=Path, required=True)
p.add_argument('--old-binary', type=Path, required=True)
p.add_argument('--save-dir', type=Path, required=True)
a = p.parse_args()
binary, old_binary, directory = a.binary.resolve(), a.old_binary.resolve(), a.save_dir.resolve()
assert not directory.exists() and ROOT/'target' in directory.parents
directory.mkdir(parents=True)
env = os.environ.copy()
rustc = Path(subprocess.check_output(['rustup', 'which', 'rustc'], text=True).strip())
env['PATH'] = os.pathsep.join([str(binary.parent/'deps'), str(rustc.parent), env.get('PATH', '')])
sha = hashlib.sha256(binary.read_bytes()).hexdigest()
old_sha = hashlib.sha256(old_binary.read_bytes()).hexdigest()
assert old_sha == '194bceaa35bba0284985b40d2219794a6409e790110f62a8f25d37478b08e5c4', 'Use the preserved pre-fix vital-stats preview'
processes, streams, peers, active = [], [], [], set()
last_input = 0.


def start(args, label, ticks, executable=None):
    log = directory/f'{label}.log'
    stream = log.open('w', encoding='utf8'); streams.append(stream)
    command = [str(executable or binary), '--server', '127.0.0.1:0', '--server-ticks', str(ticks), *args]
    process = subprocess.Popen(command, cwd=ROOT, env=env, stdout=stream, stderr=subprocess.STDOUT,
                               creationflags=subprocess.CREATE_NO_WINDOW if os.name == 'nt' else 0)
    processes.append(process)
    deadline = time.monotonic()+15
    while time.monotonic() < deadline:
        text = log.read_text(encoding='utf8'); assert process.poll() is None, text
        match = re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)', text)
        if match:
            return process, ('127.0.0.1', int(match[1]))
        time.sleep(.02)
    raise AssertionError('Sleep server did not start')


def pump(predicate, timeout=6):
    global last_input
    deadline = time.monotonic()+timeout
    while time.monotonic() < deadline:
        for peer in peers:
            peer.read()
        if time.monotonic()-last_input > .1:
            for peer in peers:
                if peer.welcome:
                    peer.input(active=peer in active)
            last_input = time.monotonic()
        if predicate():
            return
        time.sleep(.004)
    raise AssertionError(f'Sleep TCP condition timeout: {[(p.tick,p.you.get("sleep")) for p in peers]}')


def connect(address, tokens):
    peers.extend(Peer(address, token) for token in tokens)
    pump(lambda: all(peer.welcome for peer in peers))
    return peers


def command(peer, intent, accepted=True):
    sequence = peer.command(intent)
    pump(lambda: sequence in peer.results and peer.you['acknowledged'] >= sequence)
    assert peer.results[sequence] is accepted, (intent, peer.result_reasons.get(sequence))
    return sequence


def pause_save(owner, path):
    active.clear()
    for peer in peers:
        command(peer, {'Input': dict(target=None, axes=[0,0,0], yaw=0, pitch=0, jump=False,
                                    toggle_flight=False,toggle_crouch=False,dig=False,use_item=False,selected=0,active=False)})
    before = len(owner.saved_ticks)
    command(owner, 'Save')
    pump(lambda: len(owner.saved_ticks)>before)
    saved = json.loads(path.read_bytes())
    return saved


def finish(process):
    active.clear()
    for peer in peers:
        peer.close()
    peers.clear()
    assert process.wait(timeout=25) == 0


def families(actor,mode):
    active=actor['view']['inventory'];other=actor['inactive_inventory']['inventory']
    return (other,active) if mode=='Creative' else (active,other)

def persistent_players(doc):
    actors=json.loads(json.dumps(doc['players']))
    for actor in actors.values():actor['view'].pop('life',None)
    return actors

try:
    cases=[];baseline=None
    expected=[(203|(30<<14),1),(203|(1<<14),1),(203,1),(203|(27<<14),1),(9,7),(3,4),(37|(7<<14),1),(9,5),(90,1)]
    for mode in ['Survival','Creative']:
        worlds=directory/mode
        process,address=start(['--death-inventory-course','--mode',mode,'--save-dir',str(worlds)],mode+'-create',240)
        save=next(worlds.glob('*.server.json'));initial=json.loads(save.read_bytes());who=initial['local_owner'];token=initial['players'][str(who)]['token']
        if mode=='Creative':
            baseline=directory/'baseline-alive.server.json';shutil.copyfile(save,baseline)
        owner,other=connect(address,[token,None]);other_token=other.welcome['token'];other_health=other.you['health']
        command(owner,'Choke')
        pump(lambda:'pickables' in owner.view and len(owner.view['pickables'])==9 and len(other.view.get('pickables',[]))==9)
        drops=owner.view['pickables'];assert [(v['value'],v['count']) for v in drops]==expected
        assert other.view['pickables']==drops and other.you['health']==other_health
        assert owner.you['level']==5. and owner.you['life']['cause']=='Choked'
        assert all(v['position']==drops[0]['position'] and v['creation_time']==100. for v in drops)
        command(owner,'Choke',False);command(owner,'Save');stored=pause_save(owner,save)
        assert stored['elapsed']==100. and stored['version']==SAVE_VERSION
        normal,creative=families(stored['players'][str(who)],mode)
        assert all(s['count']==0 for s in normal['slots']) and creative['slots'][0]['value']==3 and creative['slots'][5]['value']==89
        assert stored['players'][str(who)]['clothing']['layers']==[[203|(32<<14)],[203|(37<<14)],[],[203|(26<<14)]]
        ids=[v['id'] for v in drops]
        duplicate=subprocess.run([str(binary),'--server','127.0.0.1:0','--load-save',str(save)],cwd=ROOT,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=5,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
        assert duplicate.returncode!=0 and b'World is already open' in duplicate.stdout
        finish(process);stored=json.loads(save.read_bytes())
        old_copy=directory/(mode+'-corrected-old-reader.server.json');shutil.copyfile(save,old_copy)
        reader=subprocess.run([str(old_binary),'--server','127.0.0.1:0','--server-ticks','1','--load-save',str(old_copy)],cwd=ROOT,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=12,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
        assert reader.returncode==0,reader.stdout
        old=json.loads(old_copy.read_bytes());assert persistent_players(old)==persistent_players(stored) and old['pickables']==stored['pickables']
        process,address=start(['--load-save',str(save)],mode+'-reload',150)
        owner,other=connect(address,[token,other_token]);pump(lambda:'pickables' in owner.view and owner.you['life']['respawn_ready'])
        assert [v['id'] for v in owner.view['pickables']]==ids and owner.you['level']==5.
        command(owner,'Respawn');pump(lambda:owner.you['health']==1.)
        stored=pause_save(owner,save);a2=stored['players'][str(who)]
        assert a2['token']==token and a2.get('inactive_inventory') is None and all(s['count']==0 for s in a2['view']['inventory']['slots'])
        finish(process)
        cases.append(dict(mode=mode,two_tcp_clients=True,predeclared_dual_inventory_scene=True,drops=9,source_order=True,normal_bag_empty_after_death=True,creative_no_op=True,once_only=True,unchanged_world_age=True,death_save_format=6,respawn_save_format=stored['version'],actual_reload_respawn=True,old_reader_preserves_corrected_save=True,duplicate_lease_rejected=True))
    # Execute the actual pre-fix production binary against the identical alive
    # private save. Reproduce the missing three normal-bag stacks, not a mock.
    initial=json.loads(baseline.read_bytes());who=initial['local_owner'];token=initial['players'][str(who)]['token']
    process,address=start(['--load-save',str(baseline)],'actual-baseline-regression',120,old_binary)
    owner,=connect(address,[token]);command(owner,'Choke');pump(lambda:'pickables' in owner.view and len(owner.view['pickables'])==6)
    assert not any(v['value'] in [3,37|(7<<14)] for v in owner.view['pickables'])
    old_saved=pause_save(owner,baseline);normal,creative=families(old_saved['players'][str(who)],'Creative')
    assert normal['slots'][0]['count']==7 and normal['slots'][10]['count']==4 and normal['slots'][25]['count']==1
    pump(lambda:owner.you['life']['respawn_ready']);command(owner,'Respawn');pump(lambda:owner.you['health']==1.)
    old_respawn=pause_save(owner,baseline)
    assert old_respawn['players'][str(who)].get('inactive_inventory') is None and len(owner.view['pickables'])==6
    finish(process)
    assert hashlib.sha256(binary.read_bytes()).hexdigest()==sha and hashlib.sha256(old_binary.read_bytes()).hexdigest()==old_sha
    report=dict(protocol=VERSION,binary_sha256=sha,baseline_binary_sha256=old_sha,corrected_processes=4,old_reader_processes=2,baseline_reproduction_processes=1,actual_baseline_missing_normal_stacks=3,actual_baseline_discards_hidden_normal_on_respawn=True,cases=cases,no_post_runtime_state_injection=True)
    (ROOT/'validation/death-inventory-server.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
finally:
    for peer in peers:
        try:peer.socket.close()
        except OSError:pass
    for process in processes:
        if process.poll() is None:process.terminate();process.wait(timeout=5)
    for stream in streams:stream.close()
