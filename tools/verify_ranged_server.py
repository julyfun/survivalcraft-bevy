"""Independent production processes, two TCP peers, ordinary weapon input and restart."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import time
from server_probe_client import Peer, wait
from protocol_version import VERSION

ROOT = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary', type=Path, required=True)
p.add_argument('--save-dir', type=Path, required=True)
p.add_argument('--mode', choices=['Survival', 'Creative'], default='Survival')
a = p.parse_args()
binary, directory = a.binary.resolve(), a.save_dir.resolve()
assert directory.is_relative_to(ROOT / 'target') and not directory.exists()
directory.parent.mkdir(parents=True, exist_ok=True)
binary_sha = hashlib.sha256(binary.read_bytes()).hexdigest()
env = os.environ.copy()
rustc = Path(subprocess.check_output(['rustup', 'which', 'rustc'], text=True).strip())
env['PATH'] = os.pathsep.join([str(binary.parent / 'deps'), str(rustc.parent), env.get('PATH', '')])
peers = []
proc = log = None


def start(restart=False):
    path = directory.parent / f'{directory.name}-{"restart" if restart else "initial"}.log'
    stream = path.open('w', encoding='utf8')
    args = [str(binary), '--server', '127.0.0.1:0', '--server-ticks', '1800', '--save-dir', str(directory)]
    args += ['--load-save', str(save)] if restart else ['--ranged-course', '--mode', a.mode]
    process = subprocess.Popen(args, cwd=ROOT, env=env, stdout=stream, stderr=subprocess.STDOUT,
                               creationflags=subprocess.CREATE_NO_WINDOW if os.name == 'nt' else 0)
    deadline = time.monotonic() + 25
    while time.monotonic() < deadline:
        text = path.read_text(encoding='utf8')
        assert process.poll() is None, text
        match = re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)', text)
        if match:
            return process, stream, ('127.0.0.1', int(match[1]))
        time.sleep(.025)
    process.terminate()
    stream.close()
    raise AssertionError('Ranged server startup timeout')


def input_value(slot=0, held=False, started=False, active=True):
    return dict(target=None, axes=[0, 0, 0], jump=False, toggle_flight=False,
                toggle_crouch=False, dig=False, use_item=False, selected=slot,
                active=active, aim=held, aim_started=started, cancel_aim=False,
                yaw=0, pitch=.45)


def request(peer, slot=0, held=False, started=False, active=True):
    return peer.command({'Input': input_value(slot, held, started, active)})


def drive(slot, held, condition, timeout=15):
    deadline, sent = time.monotonic() + timeout, 0
    while time.monotonic() < deadline:
        if time.monotonic() - sent > .05:
            request(owner, slot, held)
            request(observer, active=False)
            sent = time.monotonic()
        for peer in peers:
            peer.read()
        if condition():
            return
        time.sleep(.005)
    raise AssertionError(f'Ranged input timeout slot={slot}, held={held}, aim={owner.you.get("aim")}, stats={owner.you.get("ranged")}')


def data(slot):
    return owner.you['inventory']['slots'][slot]['value'] >> 14


def pause_save():
    sequence = request(owner, active=False)
    request(observer, active=False)
    wait(peers, lambda: owner.results.get(sequence) is True and owner.you['acknowledged'] >= sequence)
    owner.saved = False
    sequence = owner.command('Save')
    wait(peers, lambda: owner.saved and owner.results.get(sequence) is True)
    return json.loads(save.read_bytes())


def stop():
    global peers
    for peer in peers:
        peer.close()
    peers = []
    # Runtime's normal stop path uses Ctrl-C; terminating would skip final-save semantics.
    # With no active clients, ticks still advance and the bounded server run exits normally.
    proc.wait(timeout=80)
    assert proc.returncode == 0
    log.close()


def reject(message):
    rogue = socket.create_connection(address, timeout=3)
    rogue.settimeout(3)
    try:
        for value in [{'Hello': dict(version=VERSION, name='Invalid ranged input', token=None)}, message]:
            raw = json.dumps(value).encode()
            rogue.sendall(len(raw).to_bytes(4, 'little') + raw)
        try:
            while rogue.recv(65536):
                pass
        except (ConnectionResetError, ConnectionAbortedError):
            pass
    finally:
        rogue.close()


try:
    proc, log, address = start()
    save = next(directory.glob('*.server.json'))
    initial = json.loads(save.read_bytes())
    owner = Peer(address, initial['players'][str(initial['local_owner'])]['token'])
    observer = Peer(address)
    peers = [owner, observer]
    wait(peers, lambda: all(peer.welcome for peer in peers))
    tokens = [peer.welcome['token'] for peer in peers]
    request(observer, active=False)
    for slot, attacks in [(0, 1), (1, 2), (2, 3), (3, 11)]:
        request(owner, slot, True, True)
        drive(slot, True, lambda: owner.you.get('aim') is not None and
              (data(slot) & 15 == 15 if slot == 0 else data(slot) & 4 != 0 if slot >= 2 else True))
        request(owner, slot, False)
        drive(slot, False, lambda: (owner.you.get('ranged') or {}).get('attacks', 0) == attacks
              and owner.you.get('aim') is None)
    state = pause_save()
    actor = state['players'][str(owner.welcome['player'])]
    assert actor['ranged']['attacks'] == 11 and 'weapon' not in actor and 'aim' not in actor['view']
    assert any('GunSmoke' in effect for effect in owner.effects)
    assert any('GunSmoke' in effect for effect in observer.effects)
    for peer in peers:
        names = {sound['name'] for sound in peer.material_sounds}
        assert {'Audio/Bow', 'Audio/MusketFire'} <= names
    common = {s['tick'] for s in owner.snapshots} & {s['tick'] for s in observer.snapshots}
    assert len(common) > 20
    for field in ['damage', 'position', 'projectile', 'draw_duration']:
        forged = input_value(active=False)
        forged[field] = 100
        reject({'Command': dict(sequence=1, tick=owner.tick, intent={'Input': forged})})
    reject({'FireProjectile': dict(value=214, position=[0, 65, 0], velocity=[0, 0, -120])})
    stable = pause_save()
    assert stable['players'][str(owner.welcome['player'])]['ranged'] == actor['ranged']
    stop()
    proc, log, address = start(True)
    owner, observer = [Peer(address, token) for token in tokens]
    peers = [owner, observer]
    wait(peers, lambda: all(peer.welcome for peer in peers))
    restored = pause_save()
    restored_actor = restored['players'][str(owner.welcome['player'])]
    assert restored_actor['ranged'] == actor['ranged']
    assert restored_actor['view']['inventory'] == actor['view']['inventory']
    assert owner.you.get('aim') is None and not owner.effects and not observer.effects
    assert all(projectile['owner'] is None for projectile in restored['blast']['state']['projectiles']['items'])
    assert hashlib.sha256(binary.read_bytes()).hexdigest() == binary_sha
    report = dict(mode=a.mode, protocol=VERSION, save_version=restored['version'],
                  binary_sha256=binary_sha, server_processes=2, independent_tcp_clients=2,
                  attacks=11, shared_snapshot_ticks=len(common), shared_audio_and_smoke=True,
                  forged_damage_position_projectile_duration_rejected=True,
                  actual_restart_preserves_inventory_statistics=True,
                  restart_has_no_aim_or_old_effect_replay=True,
                  loaded_projectiles_have_no_owner=True, post_runtime_state_injection=False)
    (ROOT / 'validation' / f'ranged-server-{a.mode}.json').write_text(json.dumps(report, indent=2) + '\n', encoding='utf8')
    print(json.dumps(report))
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
