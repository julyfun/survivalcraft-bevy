"""Real dedicated processes and ordinary TCP sleep/wake/save/reconnect commands."""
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
p.add_argument('--old-binary', type=Path, help='Optional compatible prior reader for the separate save-version rejection gate')
p.add_argument('--save-dir', type=Path, required=True)
a = p.parse_args()
binary, directory = a.binary.resolve(), a.save_dir.resolve()
old_binary = a.old_binary.resolve() if a.old_binary else None
assert not directory.exists() and ROOT/'target' in directory.parents
directory.mkdir(parents=True)
env = os.environ.copy()
rustc = Path(subprocess.check_output(['rustup', 'which', 'rustc'], text=True).strip())
env['PATH'] = os.pathsep.join([str(binary.parent/'deps'), str(rustc.parent), env.get('PATH', '')])
sha = hashlib.sha256(binary.read_bytes()).hexdigest()
old_sha = hashlib.sha256(old_binary.read_bytes()).hexdigest() if old_binary else None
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
    # Version 7 introduced sleep data; newer world systems can raise the header.
    assert saved['version'] == SAVE_VERSION
    return saved


def finish(process):
    active.clear()
    for peer in peers:
        peer.close()
    peers.clear()
    assert process.wait(timeout=25) == 0


try:
    worlds = directory/'manual-world'
    process, address = start(['--sleep-course','manual','--save-dir',str(worlds)], 'manual-create', 360)
    save = next(worlds.glob('*.server.json'))
    original = json.loads(save.read_bytes()); owner_id = original['local_owner']
    owner_token = original['players'][str(owner_id)]['token']
    owner, other = connect(address, [owner_token,None]); active.update(peers)
    pump(lambda: all(p.you.get('sleep') for p in peers))
    other_token = other.welcome['token']
    pump(lambda: other.tick >= 35)
    command(other,'Sleep'); pump(lambda: any(n['reason']=='Uncomfortable' for n in other.sleep_notices))
    assert not other.you['sleep']['sleeping']
    command(owner,'Sleep'); pump(lambda: owner.you['sleep']['sleeping'])
    command(owner,'WakeUp',False)
    fish = owner.you['inventory']['slots'][1]
    sequence = command(owner,{'WorldDrop':dict(inventory='Bag',slot=1,expected=fish,single=False,direction=[0,0,-1])},False)
    assert 'locked' in owner.result_reasons[sequence]
    initial_position = owner.position[:]
    command(owner,{'Input':dict(target=None,axes=[1,1,1],yaw=1,pitch=1,jump=True,toggle_flight=False,toggle_crouch=True,dig=True,use_item=True,selected=0,active=True)})
    pump(lambda: owner.you['sleep']['factor']==1.)
    before = (owner.tick,owner.view['elapsed'])
    pump(lambda: owner.tick>=before[0]+20)
    normal_delta = owner.view['elapsed']-before[1]
    normal_ticks = owner.tick-before[0]
    assert abs(normal_delta-normal_ticks/30)<.0001
    assert abs(owner.position[0]-initial_position[0])<.01 and abs(owner.position[2]-initial_position[2])<.01
    pump(lambda: any(v['id']==owner_id and v.get('sleep',{}).get('sleeping') for v in other.view['others']))
    other.close(); peers.remove(other); active.remove(other)
    pump(lambda: owner.you['sleep']['manual_wake'])
    accelerated = (owner.tick,owner.view['elapsed'])
    pump(lambda: owner.tick>=accelerated[0]+8)
    fast_delta = owner.view['elapsed']-accelerated[1]
    fast_ticks = owner.tick-accelerated[0]
    assert abs(fast_delta-2*fast_ticks)<.0001
    saved = pause_save(owner,save)
    actor = saved['players'][str(owner_id)]
    assert actor['sleep']['start'] is not None and actor['sleep']['manual']
    assert actor['sleep_statistics']['went']==1 and actor['view']['inventory']['slots'][1]==fish
    assert next(v for cell,v in saved['furnaces'] if cell==[3,65,0])['slots'][3]['count']>0
    asleep = directory/'asleep-stage.server.json'; shutil.copyfile(save,asleep)
    finish(process)
    # Execute a real prior-version reader against a private copy. It must fail
    # before any save write, rather than silently discarding fatigue/spawn data.
    if old_binary:
        old_copy = directory/'old-reader.server.json'; shutil.copyfile(asleep,old_copy)
        before_sha = hashlib.sha256(old_copy.read_bytes()).hexdigest()
        refused = subprocess.run([str(old_binary),'--server','127.0.0.1:0','--load-save',str(old_copy)],cwd=ROOT,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=10,
                                 creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
        assert refused.returncode != 0 and b'Unsupported server save version' in refused.stdout, refused.stdout
        assert hashlib.sha256(old_copy.read_bytes()).hexdigest()==before_sha
        (directory/'old-reader.log').write_bytes(refused.stdout)
    process,address = start(['--load-save',str(save)],'manual-restart',210)
    owner,other = connect(address,[owner_token,other_token])
    assert owner.welcome['player']==owner_id and owner.you['sleep']['factor']==1.
    assert owner.you['sleep']['statistics']['went']==1
    active.update(peers);command(owner,'WakeUp')
    pump(lambda:not owner.you['sleep']['sleeping'] and owner.you['sleep']['factor']==0.)
    saved = pause_save(owner,save); actor = saved['players'][str(owner_id)]
    assert actor['personal_spawn'] is not None and abs(actor['personal_spawn'][0]-.5)<.01
    assert abs(actor['personal_spawn'][1]-65.1)<.001 and actor['sleep_statistics']['went']==1
    duplicate = subprocess.run([str(binary),'--server','127.0.0.1:0','--load-save',str(save)],cwd=ROOT,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=5,
                               creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
    assert duplicate.returncode!=0 and b'World is already open' in duplicate.stdout
    finish(process)
    forced_worlds=directory/'forced-world'
    process,address=start(['--sleep-course','forced','--save-dir',str(forced_worlds)],'forced-create',390)
    forced_save=next(forced_worlds.glob('*.server.json')); initial=json.loads(forced_save.read_bytes()); who=initial['local_owner']; token=initial['players'][str(who)]['token']
    owner,=connect(address,[token]);active.add(owner)
    pump(lambda:owner.you['sleep']['factor']==1.)
    command(owner,'WakeUp',False)
    pump(lambda:not owner.you['sleep']['sleeping'] and owner.you['sleep']['factor']==0.,timeout=15)
    forced_saved=pause_save(owner,forced_save); actor=forced_saved['players'][str(who)]
    assert actor['sleep_statistics']['went']==1 and actor['sleep_statistics']['slept']>180
    assert actor['personal_spawn'] is not None and not actor['sleep']['manual']
    assert next(v for cell,v in forced_saved['furnaces'] if cell==[3,65,0])['slots'][3]['count']>=20
    finish(process)
    assert hashlib.sha256(binary.read_bytes()).hexdigest()==sha
    if old_binary:
        assert hashlib.sha256(old_binary.read_bytes()).hexdigest()==old_sha
    report=dict(protocol=VERSION,binary_sha256=sha,old_binary_sha256=old_sha,successful_processes=3,duplicate_server_rejected=True,
                old_reader_rejected_without_writing=True if old_binary else None,
                legacy_reader_check='passed' if old_binary else 'not requested',two_tcp_clients=True,awake_observer_blocks_acceleration=True,
                normal_delta=normal_delta,normal_ticks=normal_ticks,accelerated_delta=fast_delta,accelerated_ticks=fast_ticks,
                asleep_save_and_reconnect=True,logical_early_wake=True,inventory_and_movement_locked=True,
                furnace_advanced_in_sleep=True,forced_sleep_and_automatic_wake=True,personal_spawn_persisted=True,
                no_post_runtime_state_injection=True)
    (ROOT/'validation/sleep-server.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
finally:
    for peer in peers:
        try:peer.socket.close()
        except OSError:pass
    for process in processes:
        if process.poll() is None:process.terminate();process.wait(timeout=5)
    for stream in streams:stream.close()
