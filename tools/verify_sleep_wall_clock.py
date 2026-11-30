"""Measure authoritative sleep speed with real TCP inputs and a monotonic wall clock."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import time
from server_probe_client import Peer

ROOT = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary', type=Path, required=True)
p.add_argument('--save-dir', type=Path, required=True)
a = p.parse_args()
binary, directory = a.binary.resolve(), a.save_dir.resolve()
assert directory.is_relative_to(ROOT/'target') and not directory.exists()
directory.mkdir(parents=True)
env = os.environ.copy()
env['PATH'] = os.pathsep.join([str(binary.parent/'deps'), subprocess.check_output(
    ['rustc', '--print', 'target-libdir'], text=True).strip(), env['PATH']])
sha = hashlib.sha256(binary.read_bytes()).hexdigest()
reports = []

for kind in ['manual', 'forced', 'night', 'multiplayer']:
    case = directory/kind
    case.mkdir()
    peers = []
    active = set()
    last_input = 0.
    with (case/'server.log').open('w', encoding='utf8') as log:
        process = subprocess.Popen([str(binary), '--server', '127.0.0.1:0', '--server-ticks', '660',
                                    '--sleep-course', kind, '--save-dir', str(case/'world')],
                                   cwd=ROOT, env=env, stdout=log, stderr=subprocess.STDOUT,
                                   creationflags=subprocess.CREATE_NO_WINDOW if os.name == 'nt' else 0)
        try:
            deadline = time.monotonic()+20
            while time.monotonic() < deadline:
                match = re.search(r'listening on 127\.0\.0\.1:(\d+)', (case/'server.log').read_text())
                if match:
                    break
                assert process.poll() is None
                time.sleep(.03)
            assert match
            save = next((case/'world').glob('*.server.json'))
            original = json.loads(save.read_bytes())
            owner_token = original['players'][str(original['local_owner'])]['token']
            address = ('127.0.0.1', int(match[1]))
            owner = Peer(address, owner_token)
            peers.append(owner)
            active.add(owner)

            def pump(predicate, timeout=15):
                global last_input
                end = time.monotonic()+timeout
                while time.monotonic() < end:
                    for peer in peers:
                        peer.read()
                    now = time.monotonic()
                    if now-last_input > .08:
                        for peer in peers:
                            if peer.welcome:
                                peer.input(active=peer in active)
                        last_input = now
                    if predicate():
                        return
                    time.sleep(.002)
                raise AssertionError('Sleep wall-clock condition timed out')

            def measure(seconds):
                start = time.monotonic()
                elapsed, tick = owner.view['elapsed'], owner.tick
                pump(lambda: time.monotonic()-start >= seconds)
                wall = time.monotonic()-start
                delta = owner.view['elapsed']-elapsed
                return dict(wall_seconds=wall, game_seconds=delta, ticks=owner.tick-tick, multiplier=delta/wall)

            def command(peer, intent):
                sequence = peer.command(intent)
                pump(lambda: sequence in peer.results)
                assert peer.results[sequence], (intent, peer.result_reasons.get(sequence))

            pump(lambda: owner.welcome is not None)
            if kind == 'multiplayer':
                companion = next(v for k, v in original['players'].items() if k != str(original['local_owner']))
                other = Peer(address, companion['token'])
                peers.append(other)
                active.add(other)
                pump(lambda: other.welcome is not None)
                command(owner, 'Sleep')
                pump(lambda: owner.you['sleep']['factor'] == 1.)
                one_awake = measure(1.)
                assert .75 < one_awake['multiplier'] < 1.25, one_awake
                command(other, 'Sleep')
                fading = measure(.6)
                assert .75 < fading['multiplier'] < 1.25 and other.you['sleep']['factor'] < 1., fading
                pump(lambda: owner.you['sleep']['factor'] == other.you['sleep']['factor'] == 1.)
                together = measure(1.)
                assert 45 < together['multiplier'] < 75, together
                command(other, 'WakeUp')
                pump(lambda: not other.you['sleep']['sleeping'])
                wake_tick = owner.tick
                pump(lambda: owner.tick > wake_tick+5)
                woke = measure(1.)
                assert .75 < woke['multiplier'] < 1.25, woke
                other.close()
                active.remove(other)
                peers.remove(other)
                pump(lambda: owner.tick > other.tick+5)
                resumed = measure(1.)
                assert 45 < resumed['multiplier'] < 75, resumed
                report = dict(kind=kind, one_awake=one_awake, still_fading=fading, together=together,
                              one_woke=woke, disconnected=resumed, two_real_tcp_clients=True)
                reports.append(report)
                print(json.dumps(report), flush=True)
                continue
            started = time.monotonic()
            if kind != 'forced':
                command(owner, 'Sleep')
            pump(lambda: owner.you['sleep']['factor'] == 1.)
            fully_asleep = time.monotonic()
            accelerated = measure(1.2 if kind == 'manual' else 2.2)
            assert 45 < accelerated['multiplier'] < 75, accelerated
            report = dict(kind=kind, accelerated=accelerated)
            if kind == 'manual':
                other = Peer(address)
                peers.append(other)
                active.add(other)
                pump(lambda: other.welcome is not None)
                pump(lambda: owner.tick > other.welcome['tick']+5)
                veto = measure(1.)
                assert .75 < veto['multiplier'] < 1.25, veto
                other.close()
                active.remove(other)
                peers.remove(other)
                pump(lambda: owner.tick > other.tick+5)
                resumed = measure(1.)
                assert 45 < resumed['multiplier'] < 75, resumed
                report.update(awake_observer=veto, resumed=resumed)
            else:
                pump(lambda: not owner.you['sleep']['sleeping'] and owner.you['sleep']['factor'] == 0.)
                report['automatic_wake'] = True
                report['from_request_seconds'] = time.monotonic()-started
                report['fully_asleep_to_wake_seconds'] = time.monotonic()-fully_asleep
                if kind == 'night':
                    day = owner.view['environment']
                    assert abs(day['time_of_day']-day['starts'][1]) < .003
                    report['wake_environment'] = day
                    assert 7 < report['from_request_seconds'] < 13, report
            reports.append(report)
            print(json.dumps(report), flush=True)
        finally:
            for peer in peers:
                peer.close()
            try:
                assert process.wait(timeout=30) == 0
            except subprocess.TimeoutExpired:
                process.terminate()
                process.wait(timeout=5)
                raise

assert hashlib.sha256(binary.read_bytes()).hexdigest() == sha
(directory/'report.json').write_text(json.dumps(dict(binary_sha256=sha, cases=reports,
    real_tcp=True, no_post_runtime_state_injection=True), indent=2)+'\n', encoding='utf8')
