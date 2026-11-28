"""Real TCP fatigue, tired save/restart, recovery, movement and read-only replication."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import time
from protocol_version import VERSION
from server_probe_client import Peer, wait

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--binary', type=Path, required=True)
parser.add_argument('--save-dir', type=Path, required=True)
parser.add_argument('--output', type=Path, default=Path('validation/metabolism-server-probe.json'))
args = parser.parse_args()
args.save_dir.mkdir(parents=True, exist_ok=True)
save = args.save_dir/'survival-metabolism-course-42.server.json'
assert not save.exists(), 'Use a fresh isolated save directory'


def start(suffix):
    path = args.save_dir/f'server-{suffix}.log'
    log = path.open('w', encoding='utf-8')
    proc = subprocess.Popen([str(args.binary.resolve()), '--server', '127.0.0.1:0',
                             '--metabolism-course', '--server-ticks', '660',
                             '--save-dir', str(args.save_dir.resolve())],
                            stdout=log, stderr=subprocess.STDOUT,
                            creationflags=subprocess.CREATE_NO_WINDOW if os.name == 'nt' else 0)
    deadline = time.monotonic()+12
    while time.monotonic() < deadline:
        text = path.read_text(encoding='utf-8')
        assert proc.poll() is None, text
        match = re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)', text)
        if match:
            return proc, log, ('127.0.0.1', int(match[1]))
        time.sleep(.03)
    raise AssertionError('Production metabolism server failed to start')


def meta(owner):
    return owner.you.get('metabolism')


def drive(owner, observer, predicate, axes=(0, 0, 0), jump=False, timeout=15):
    deadline = time.monotonic()+timeout
    while time.monotonic() < deadline:
        requested = jump() if callable(jump) else jump
        owner.input(axes=axes, active=True, jump=requested)
        observer.input()
        for peer in (owner, observer):
            peer.read()
        if predicate():
            return
        time.sleep(.025)
    raise AssertionError(f'Normal physiology route timed out: {meta(owner)}')


def walk_rate(owner, observer):
    began = owner.view['game_time']
    initial = owner.position[2]
    drive(owner, observer, lambda: owner.view['game_time']-began >= 1.3, axes=(0, 0, 1))
    return (owner.position[2]-initial)/(owner.view['game_time']-began)


def pause_save(owner, observer):
    sequence = owner.input()
    observer.input()
    wait([owner, observer], lambda: owner.results.get(sequence) is True
         and owner.you['acknowledged'] >= sequence)
    owner.saved = False
    sequence = owner.command('Save')
    wait([owner, observer], lambda: owner.saved and owner.results.get(sequence) is True)
    data = json.loads(save.read_bytes())
    actor = data['players'][str(owner.you['id'])]
    assert actor['metabolism']['stamina'] == meta(owner)['stamina']
    assert set(actor['metabolism']) == {'stamina', 'satiation', 'random'}
    return data


proc, log, address = start('tired')
peers = []
try:
    owner, observer = Peer(address), Peer(address)
    peers = [owner, observer]
    wait(peers, lambda: owner.welcome and observer.welcome)
    observer.input()
    drive(owner, observer, lambda: meta(owner) is not None and abs(owner.position[1]-66.54875183105469) < .01)
    assert meta(owner)['stamina'] == 1
    began = owner.view['game_time']
    drive(owner, observer, lambda: meta(owner)['stamina'] < .04,
          jump=lambda: (owner.view['game_time']-began) % .15 < .07, timeout=10)
    minimum = meta(owner)['stamina']
    rest = owner.view['game_time']
    drive(owner, observer, lambda: owner.view['game_time']-rest > 1.1
          and abs(owner.position[1]-66.54875183105469) < .01)
    assert meta(owner)['breath']['playing']
    tired_rate = walk_rate(owner, observer)
    first = pause_save(owner, observer)
    identity = owner.you['id']
    position = owner.position.copy()
    tired = meta(owner).copy()
    wait(peers, lambda: any(v['id'] == identity and v['metabolism'] == tired for v in observer.view['others']))
    assert tired['stamina'] < .3 and tired['breath']['playing']
    tokens = [peer.welcome['token'] for peer in peers]
    for peer in peers:
        peer.close()
    peers = []
    proc.wait(timeout=25)
    assert proc.returncode == 0
    log.close()
    proc, log, address = start('recovered')
    owner, observer = Peer(address, tokens[0]), Peer(address, tokens[1])
    peers = [owner, observer]
    wait(peers, lambda: owner.welcome and observer.welcome)
    assert owner.you['id'] == identity and owner.position == position
    restored = meta(owner)
    assert restored['stamina'] == tired['stamina'] and not restored['breath']['playing']
    old = first['players'][str(identity)]
    assert owner.you['food'] == old['view']['food']
    # A real paused Save serializes the newly loaded Core before any active input.
    after_load = pause_save(owner, observer)['players'][str(identity)]
    assert after_load['metabolism'] == old['metabolism']
    drive(owner, observer, lambda: meta(owner)['breath']['playing'])
    drive(owner, observer, lambda: meta(owner)['stamina'] > .85, timeout=15)
    assert not meta(owner)['breath']['playing']
    recovered_rate = walk_rate(owner, observer)
    assert recovered_rate > 1.2*tired_rate, (tired_rate, recovered_rate)
    final = pause_save(owner, observer)
    assert final['players'][str(identity)]['metabolism']['stamina'] > .8
    assert final['players'][str(identity)]['metabolism']['random'] == old['metabolism']['random']
    for peer in peers:
        peer.close()
    peers = []
    proc.wait(timeout=25)
    assert proc.returncode == 0
    report = dict(protocol=VERSION, real_production_server_processes=2, independent_tcp_peers=2,
                  ordinary_full_stamina_start=True, repeated_jump_requests_consume_energy=True,
                  minimum_stamina=minimum, tired_walk_rate=tired_rate, recovered_walk_rate=recovered_rate,
                  tired_saved_stamina=tired['stamina'], temporary_panting_playing_before_save=True,
                  observer_readonly_state_matches=True, paused_save_acknowledged=True,
                  real_restart_preserves_pose_food_stamina_satiation_rng=True,
                  load_stops_transient_panting=True, normal_input_restarts_current_panting=True,
                  rest_recovers_and_stops_panting=True, recovery_restores_walk_speed=True,
                  post_transfer_state_injection=False,
                  actions='normal Input (jump/backward walk/rest/pause), acknowledged Save only')
    args.output.write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
    print(json.dumps(report, indent=2))
finally:
    for peer in peers:
        peer.socket.close()
    if proc.poll() is None:
        proc.terminate()
        proc.wait(timeout=5)
    log.close()
