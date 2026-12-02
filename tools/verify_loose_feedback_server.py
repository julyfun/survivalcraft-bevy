"""Reload a private native world, mine support, save mid-fall and resume in a new process."""
import argparse, hashlib, json, math, os, re, shutil, subprocess, time
from pathlib import Path
from server_probe_client import Peer
from protocol_version import VERSION

ROOT = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary', type=Path, required=True)
p.add_argument('--native-dir', type=Path, required=True)
p.add_argument('--save-dir', type=Path, required=True)
a = p.parse_args()
exe, native, output = a.binary.resolve(), a.native_dir.resolve(), a.save_dir.resolve()
assert output.is_relative_to(ROOT / 'target') and not output.exists()
assert native.is_relative_to(ROOT / 'target')
output.mkdir(parents=True)
source = next((native / 'en-US-dpi2' / 'world').rglob('*.server.json'))
source_hash = hashlib.sha256(source.read_bytes()).hexdigest()
sha = hashlib.sha256(exe.read_bytes()).hexdigest()
save = output / source.name
shutil.copy2(source, save)
initial = json.loads(save.read_bytes())
tokens = [next(iter(initial['players'].values()))['token'], None]
env = os.environ.copy()
env['PATH'] = os.pathsep.join([str(exe.parent / 'deps'), subprocess.check_output(['rustc', '--print', 'target-libdir'], text=True).strip(), env['PATH']])
before = None
runs = []

def value(peer, point):
    x, y, z = point
    chunk = peer.chunks.get((x // 16, z // 16))
    if not chunk:
        return None
    at = y + 256 * ((x & 15) + 16 * (z & 15))
    for count, block in chunk['runs']:
        if at < count:
            return block
        at -= count
    raise AssertionError('Invalid chunk')

for stage in ['save-mid-fall', 'resume-after-restart']:
    path = output / f'{stage}.log'
    peers = []
    process = None
    active = mining = False
    mine_point = [0, 39, -2]
    last = 0.
    try:
        with path.open('wb') as log:
            process = subprocess.Popen([str(exe), '--server', '127.0.0.1:0', '--server-ticks', '240', '--no-natural-spawns', '--load-save', str(save), '--save-dir', str(output)], cwd=ROOT, env=env, stdout=log, stderr=subprocess.STDOUT, creationflags=subprocess.CREATE_NO_WINDOW if os.name == 'nt' else 0)
            deadline = time.monotonic() + 20
            while time.monotonic() < deadline:
                text = path.read_text(encoding='utf8')
                assert process.poll() is None, text
                match = re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)', text)
                if match:
                    break
                time.sleep(.02)
            else:
                raise AssertionError('Server startup timeout')
            peers = [Peer(('127.0.0.1', int(match[1])), token) for token in tokens]

            def input_for(index):
                if index == 0 and mining:
                    point = mine_point
                    delta = [p + .5 - q for p, q in zip(point, peers[0].position)]
                    chunk = peers[0].chunks[(0, -1)]
                    return {'Input': dict(active=active, selected=1, target=dict(cell=point, value=value(peers[0], point), revision=chunk['revision']), axes=[0, 0, 0], yaw=math.atan2(-delta[0], -delta[2]), pitch=math.atan2(delta[1], math.hypot(delta[0], delta[2])), jump=False, toggle_flight=False, toggle_crouch=False, dig=True, use_item=False)}
                return {'Input': dict(active=active and index == 0, selected=1 if index == 0 else 0, target=None, axes=[0, 0, 0], yaw=0, pitch=0, jump=False, toggle_flight=False, toggle_crouch=False, dig=False, use_item=False)}

            def pump(predicate, timeout=5):
                global last
                end = time.monotonic() + timeout
                while time.monotonic() < end:
                    for peer in peers:
                        peer.read()
                    if time.monotonic() - last > .08:
                        for i, peer in enumerate(peers):
                            if peer.welcome:
                                peer.command(input_for(i))
                        last = time.monotonic()
                    if predicate():
                        return
                    time.sleep(.003)
                raise AssertionError((stage, [p.you.get('mining') for p in peers], [p.moving for p in peers], [list(p.result_reasons.values())[-3:] for p in peers]))

            pump(lambda: all(p.welcome and p.moving for p in peers))
            tokens = [p.welcome['token'] for p in peers]
            if before is None:
                pump(lambda: value(peers[0], [0, 39, -3]) == 3)
                active = mining = True
                peers[0].command(input_for(0))
                # Excavate the nearer floor first; the ordinary authority ray
                # correctly occludes support beneath the column until then.
                pump(lambda: value(peers[0], mine_point) == 0)
                mine_point = [0, 39, -3]
                peers[0].command(input_for(0))
                pump(lambda: all(p.moving['active'] for p in peers))
                active = mining = False
                sequences = [p.command(input_for(i)) for i, p in enumerate(peers)]
                pump(lambda: all(p.results.get(s) for p, s in zip(peers, sequences)))
            else:
                assert all(p.moving['active'] == before['moving_blocks']['sets'] for p in peers)
                active = True
                peers[0].command(input_for(0))
                pump(lambda: all(not p.moving['active'] and p.moving['settled'] for p in peers))
                pump(lambda: all([value(p, [0, y, -3]) for y in range(39, 43)] == [7, 6, 7, 0] for p in peers))
                active = False
                sequences = [p.command(input_for(i)) for i, p in enumerate(peers)]
                pump(lambda: all(p.results.get(s) for p, s in zip(peers, sequences)))
            frozen = peers[0].moving['active']
            tick = peers[0].tick
            pump(lambda: all(p.tick >= tick + 3 for p in peers))
            assert all(p.moving['active'] == frozen for p in peers)
            saved_count = len(peers[0].saved_ticks)
            peers[0].command('Save')
            pump(lambda: len(peers[0].saved_ticks) > saved_count)
            stored = json.loads(save.read_bytes())
            assert stored['version'] == 15 and stored['moving_blocks']['sets'] == frozen
            if before is None:
                assert len(frozen) == 1 and 39 < frozen[0]['position'][1] < 40
            else:
                assert not frozen
            common = set(peers[0].moving_frames) & set(peers[1].moving_frames)
            assert common and all(peers[0].moving_frames[t] == peers[1].moving_frames[t] for t in common)
            runs.append(dict(stage=stage, matching_moving_ticks=len(common), paused=True, saved=True, active_sets=len(frozen)))
            before = stored
            for peer in peers:
                peer.close()
            peers.clear()
            process.wait(timeout=15)
            assert process.returncode == 0, path.read_text(encoding='utf8')
            assert json.loads(save.read_bytes())['moving_blocks']['sets'] == frozen
    finally:
        for peer in peers:
            try:
                peer.close()
            except OSError:
                pass
        if process and process.poll() is None:
            try:
                process.wait(timeout=12)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=5)
    print(runs[-1], flush=True)
assert hashlib.sha256(source.read_bytes()).hexdigest() == source_hash
assert hashlib.sha256(exe.read_bytes()).hexdigest() == sha
(output / 'report.json').write_text(json.dumps(dict(protocol=VERSION, binary_sha256=sha, independent_server_processes=2, tcp_clients_per_process=2, cases=runs, post_runtime_state_injection=False, private_source_unchanged=True), indent=2) + '\n', encoding='utf8')
