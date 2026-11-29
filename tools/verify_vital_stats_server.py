"""Real dedicated processes: private statistics snapshots, canonical self-injury, death, reload and old save reader."""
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
from protocol_version import VERSION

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
processes, streams, peers, active = [], [], [], set()
last_input = 0.


def start(args, label, ticks):
    log = directory/f'{label}.log'
    stream = log.open('w', encoding='utf8'); streams.append(stream)
    command = [str(binary), '--server', '127.0.0.1:0', '--server-ticks', str(ticks), *args]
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


try:
    cases=[]
    for mode in ['Survival','Creative']:
        worlds=directory/mode
        process,address=start(['--vital-stats-course','--mode',mode,'--save-dir',str(worlds)],mode+'-create',300)
        save=next(worlds.glob('*.server.json'));initial=json.loads(save.read_bytes());owner_id=initial['local_owner'];token=initial['players'][str(owner_id)]['token']
        owner,other=connect(address,[token,None]);other_token=other.welcome['token']
        command(owner,'InspectStats');pump(lambda:owner.view.get('stats') is not None)
        assert other.view.get('stats') is None
        stats=owner.view['stats'];assert stats['bars'][0]==owner.you['health'] and len(stats['details'])==4
        assert (stats['headline'][1] is None)==(mode=='Creative')
        command(owner,'CloseCrafting');pump(lambda:owner.view.get('stats') is None)
        command(owner,'InspectStats');before=owner.you['health'];other_health=other.you['health']
        command(owner,'Choke');assert abs(owner.you['health']-(before-.1))<.0000001
        assert other.you['health']==other_health
        command(owner,'Save');stored=pause_save(owner,save)
        assert 'inspecting_stats' not in stored['players'][str(owner_id)] and 'stats' not in stored['players'][str(owner_id)]['view']
        for _ in range(6):command(owner,'Choke')
        pump(lambda:owner.you['health']==0 and owner.you['life']['cause']=='Choked' and len(owner.view.get('pickables',[]))>0)
        command(owner,'Choke',False);command(owner,'InspectStats',False)
        assert owner.view.get('stats') is None
        drops=[(v['id'],v['value'],v['count']) for v in owner.view['pickables']]
        stored=pause_save(owner,save);assert stored['players'][str(owner_id)]['life']['death_time'] is not None
        assert not active and stored['elapsed']==100.,'Paused death must not advance world'
        duplicate=subprocess.run([str(binary),'--server','127.0.0.1:0','--load-save',str(save)],cwd=ROOT,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=5,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
        assert duplicate.returncode!=0 and b'World is already open' in duplicate.stdout
        finish(process)
        # Goodbye can acknowledge an already queued inactive keepalive before
        # the ServerApp's final save. Compare the actual closed-world file.
        stored=json.loads(save.read_bytes())
        old_copy=directory/(mode+'-old-reader.server.json');shutil.copyfile(save,old_copy)
        compatible=subprocess.run([str(old_binary),'--server','127.0.0.1:0','--server-ticks','1','--load-save',str(old_copy)],cwd=ROOT,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=12,creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
        assert compatible.returncode==0,compatible.stdout
        old=json.loads(old_copy.read_bytes())
        def persistent_players(doc):
            actors=json.loads(json.dumps(doc['players']))
            for actor in actors.values(): actor['view'].pop('life',None)
            return actors
        assert persistent_players(old)==persistent_players(stored) and old['pickables']==stored['pickables'] and old['elapsed']==stored['elapsed']
        (directory/(mode+'-old-reader.log')).write_bytes(compatible.stdout)
        process,address=start(['--load-save',str(save)],mode+'-reload',150)
        owner,other=connect(address,[token,other_token]);pump(lambda:'pickables' in owner.view and owner.you.get('life',{}).get('respawn_ready'))
        assert owner.welcome['player']==owner_id and owner.view.get('stats') is None
        assert [(v['id'],v['value'],v['count']) for v in owner.view['pickables']]==drops
        command(owner,'Respawn');pump(lambda:owner.you['health']==1.)
        command(owner,'InspectStats');pump(lambda:owner.view.get('stats') is not None)
        command(owner,'CloseCrafting');stored=pause_save(owner,save)
        assert stored['players'][str(owner_id)]['token']==token
        finish(process)
        cases.append(dict(mode=mode,two_tcp_clients=True,owner_only_projection=True,creative_infinite_resilience=mode=='Creative',self_damage=.1,paused_death_drops_once=True,dead_commands_rejected=True,death_save_reload_respawn=True,save_format=stored['version'],old_protocol33_reader_preserves_gameplay=True,duplicate_lease_rejected=True))
    assert hashlib.sha256(binary.read_bytes()).hexdigest()==sha and hashlib.sha256(old_binary.read_bytes()).hexdigest()==old_sha
    report=dict(protocol=VERSION,binary_sha256=sha,old_binary_sha256=old_sha,successful_processes=4,cases=cases,no_post_runtime_state_injection=True)
    (ROOT/'validation/vital-stats-server.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
finally:
    for peer in peers:
        try:peer.socket.close()
        except OSError:pass
    for process in processes:
        if process.poll() is None:process.terminate();process.wait(timeout=5)
    for stream in streams:stream.close()
