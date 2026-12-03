"""Normal keg placement/match input, two TCP clients and actual mid-fuse restart."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import re
import subprocess
import time
from server_probe_client import Peer, wait
from native_runtime import environment
from protocol_version import VERSION

ROOT = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary', type=Path, required=True)
p.add_argument('--save-dir', type=Path, required=True)
p.add_argument('--mode', choices=['Survival'], default='Survival')
a = p.parse_args()
binary, directory = a.binary.resolve(), a.save_dir.resolve()
assert directory.is_relative_to(ROOT / 'target') and not directory.exists()
directory.parent.mkdir(parents=True, exist_ok=True)
peers = []
proc = log = None
point = [0, 65, 2]


def start(restart=False):
    path = directory.parent / f'{directory.name}-{"restart" if restart else "initial"}.log'
    stream = path.open('w', encoding='utf-8')
    args = [str(binary), '--server', '127.0.0.1:0', '--server-ticks', '600',
            '--no-natural-spawns', '--save-dir', str(directory)]
    args += ['--load-save', str(save)] if restart else ['--blast-course', '--mode', a.mode]
    process = subprocess.Popen(args, cwd=ROOT, env=environment(binary), stdout=stream,
                               stderr=subprocess.STDOUT,
                               creationflags=subprocess.CREATE_NO_WINDOW if os.name == 'nt' else 0)
    deadline = time.monotonic() + 25
    while time.monotonic() < deadline:
        text = path.read_text(encoding='utf-8')
        assert process.poll() is None, text
        match = re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)', text)
        if match:
            return process, stream, ('127.0.0.1', int(match[1]))
        time.sleep(.025)
    process.terminate()
    process.wait(timeout=5)
    stream.close()
    raise AssertionError('Munition server startup timeout')


def cell(peer, pos):
    chunk = peer.chunks.get((pos[0] >> 4, pos[2] >> 4))
    if chunk is None:
        return None
    index = pos[1] + 256 * ((pos[0] & 15) + 16 * (pos[2] & 15))
    for count, value in chunk['runs']:
        if index < count:
            return value
        index -= count
    raise AssertionError('Short authoritative chunk')


def request(pos, slot, use=False, active=True):
    target = None
    yaw = pitch = 0.
    if pos is not None:
        target = dict(cell=pos, value=cell(owner, pos), revision=owner.chunks[(pos[0] >> 4, pos[2] >> 4)]['revision'])
        delta = [pos[0] + .5 - owner.position[0], pos[1] + .5 - owner.position[1], pos[2] + .5 - owner.position[2]]
        yaw, pitch = math.atan2(-delta[0], -delta[2]), math.atan2(delta[1], math.hypot(delta[0], delta[2]))
    sequence = owner.command({'Input': dict(target=target, axes=[0, 0, 0], yaw=yaw, pitch=pitch,
                                jump=False, toggle_flight=False, toggle_crouch=False,
                                dig=False, use_item=use, selected=slot, active=active)})
    wait(peers, lambda: owner.results.get(sequence) is True)


def attach(address, tokens):
    global peers, owner, observer
    owner, observer = [Peer(address, token) for token in tokens]
    peers = [owner, observer]
    wait(peers, lambda: all(peer.welcome for peer in peers))
    for peer in peers:
        seq = peer.input(active=False)
        wait(peers, lambda: peer.results.get(seq) is True)
    wait(peers, lambda: all('creatures' in peer.view and cell(peer, point) is not None for peer in peers))


def save_world():
    for peer in peers:
        seq = peer.input(active=False)
        wait(peers, lambda: peer.results.get(seq) is True)
    owner.saved = False
    seq = owner.command('Save')
    wait(peers, lambda: owner.results.get(seq) is True and owner.saved)
    return json.loads(save.read_bytes())


def stop():
    global peers
    for peer in peers:
        peer.close()
    peers = []
    proc.wait(timeout=35)
    assert proc.returncode == 0
    log.close()


try:
    proc, log, address = start()
    save = next(directory.glob('*.server.json'))
    initial = json.loads(save.read_bytes())
    owner_id = str(initial['local_owner'])
    tokens = [initial['players'][owner_id]['token'], None]
    attach(address, tokens)
    tokens[1] = observer.welcome['token']
    assert owner.you['inventory']['slots'][1]['value'] == 105
    assert owner.you['inventory']['slots'][2]['value'] == 108
    request([0, 64, 2], 1, True)
    wait(peers, lambda: all(cell(peer, point) & 1023 == 105 for peer in peers))
    request(None, 2, False)
    # The source player controller has a 0.33-second action gate.
    deadline = time.monotonic() + .45
    while time.monotonic() < deadline:
        request(None, 2, False)
    request(point, 2, True)
    first = save_world()
    fuses = first['blast']['state']['fuses']
    assert len(fuses) == 1 and fuses[0]['cell'] == point and 5.5 < fuses[0]['remaining'] <= 7., fuses
    rng = first['blast']['state']['fuse_random']
    assert first.get('natural') is None
    stop()
    proc, log, address = start(True)
    attach(address, tokens)
    restored = save_world()
    assert restored['blast']['state']['fuses'] == fuses
    assert restored['blast']['state']['fuse_random'] == rng
    assert all(cell(peer, point) & 1023 == 105 for peer in peers)
    assert restored.get('natural') is None
    deadline = time.monotonic() + 12
    while time.monotonic() < deadline:
        request(None, 2, False)
        if all(cell(peer, point) & 1023 != 105 and any(e.get('Explosion', {}).get('center') == point for e in peer.effects) for peer in peers):
            break
        time.sleep(.02)
    else:
        raise AssertionError(('Authoritative fuse failed to explode', cell(owner, point), owner.effects, observer.effects))
    after = save_world()
    assert all(fuse['cell'] != point for fuse in after['blast']['state']['fuses'])
    report = dict(mode=a.mode, protocol=VERSION, binary_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),
                  server_processes=2, independent_tcp_clients=2, normal_keg_placement_and_match=True,
                  mid_fuse_remaining_and_rng_survive_actual_restart=True,
                  observer_receives_authoritative_explosion=True, terrain_callback_removes_resident_fuse=True)
    (directory.parent / f'munitions-{a.mode}.json').write_text(json.dumps(report, indent=2), encoding='utf-8')
    print(json.dumps(report, indent=2), flush=True)
    stop()
finally:
    for peer in peers:
        try:
            peer.close()
        except OSError:
            pass
    if proc is not None and proc.poll() is None:
        proc.terminate()
        proc.wait(timeout=5)
    if log is not None:
        log.close()
