"""Real dedicated process + native client; drive the shared form using UI events.

Only private target directories and owned child processes are touched. No world,
Session, camera, credentials or Core is injected into the running client.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import time

from PIL import Image
from native_runtime import environment
from protocol_version import VERSION

ROOT = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--binary', type=Path, required=True)
parser.add_argument('--save-dir', type=Path, required=True)
args = parser.parse_args()
binary, output = args.binary.resolve(), args.save_dir.resolve()
assert output.is_relative_to(ROOT / 'target') and not output.exists()
output.mkdir(parents=True)
sha = hashlib.sha256(binary.read_bytes()).hexdigest()
env = environment(binary)
cases = []

# Exercise the real headless Bevy exit path, not only Service::finish in tests.
empty = output / 'empty-shutdown'
for corrupt in [False, True]:
    if corrupt:
        (empty / 'dedicated.server.json').write_bytes(b'private corrupt fixture')
    with (output / f'bootstrap-{corrupt}.log').open('wb') as log:
        result = subprocess.run([str(binary), '--server', '127.0.0.1:0', '--server-ticks', '3',
                                 '--save-dir', str(empty)], cwd=ROOT, env=env,
                                stdout=log, stderr=subprocess.STDOUT, timeout=30,
                                creationflags=subprocess.CREATE_NO_WINDOW if os.name == 'nt' else 0)
    if corrupt:
        assert result.returncode != 0
        assert (empty / 'dedicated.server.json').read_bytes() == b'private corrupt fixture'
    else:
        assert result.returncode == 0
        assert not (empty / 'dedicated.server.json').exists()


def send(sock, message):
    body = json.dumps(message).encode()
    sock.sendall(struct.pack('<I', len(body)) + body)


def receive(sock):
    def exact(n):
        body = b''
        while len(body) < n:
            part = sock.recv(n - len(body))
            assert part, 'Server disconnected'
            body += part
        return body
    return json.loads(exact(struct.unpack('<I', exact(4))[0]))


for locale in ['zh-CN', 'en-US']:
    folder = output / locale
    folder.mkdir()
    client_root = folder / 'client'
    world_root = folder / 'server'
    with socket.socket() as available:
        available.bind(('127.0.0.1', 0))
        port = available.getsockname()[1]
    endpoint = f'127.0.0.1:{port}'
    for kind in ['wait', 'create', 'rejoin']:
        case = folder / kind
        case.mkdir()
        server_root = folder / 'waiting-server' if kind == 'wait' else world_root
        with (case / 'server.log').open('wb') as log:
            server = subprocess.Popen([str(binary), '--server', endpoint, '--save-dir', str(server_root)],
                                      cwd=ROOT, env=env, stdout=log, stderr=subprocess.STDOUT,
                                      creationflags=subprocess.CREATE_NO_WINDOW if os.name == 'nt' else 0)
            owner = None
            try:
                deadline = time.monotonic() + 15
                while True:
                    assert server.poll() is None, (case / 'server.log').read_text(errors='replace')
                    try:
                        with socket.create_connection(('127.0.0.1', port), timeout=.3):
                            break
                    except OSError:
                        assert time.monotonic() < deadline
                        time.sleep(.1)
                if kind == 'wait':
                    owner = socket.create_connection(('127.0.0.1', port), timeout=3)
                    send(owner, {'Hello': {'version': VERSION, 'name': 'Held Creator', 'token': None}})
                    assert receive(owner)['WorldSetup']['state'] == 'Create'
                report_path = ROOT / f'validation/server-setup-native-{locale}.json'
                previous = report_path.read_bytes() if report_path.exists() else None
                try:
                    with (case / 'client.log').open('wb') as client_log:
                        client = subprocess.Popen([str(binary), '--connect', endpoint, '--name', 'Setup Player',
                            '--capture-server-setup', kind, '--locale', locale, '--save-dir', str(client_root)],
                            cwd=ROOT, env=env, stdout=client_log, stderr=subprocess.STDOUT,
                            creationflags=subprocess.CREATE_NO_WINDOW if os.name == 'nt' else 0)
                        try:
                            # Keep the simulated owner alive without granting
                            # creation rights or mutating the graphical client.
                            deadline = time.monotonic() + 165
                            while client.poll() is None:
                                if owner:
                                    send(owner, {'Ping': {'nonce': 1}})
                                    assert receive(owner) == {'Pong': {'nonce': 1}}
                                assert time.monotonic() < deadline, 'Native client timeout'
                                time.sleep(.5)
                            assert client.returncode == 0, (case / 'client.log').read_text(errors='replace')[-6000:]
                        finally:
                            if client.poll() is None:
                                client.kill()
                                client.wait(timeout=5)
                    report = json.loads(report_path.read_bytes())
                    assert report['ordinary_picking_and_keyboard_events']
                    assert not report['physical_input_claimed'] and not report['core_session_or_camera_injection']
                    assert report['worlds'] == 0 and report['server_setup'] == kind
                    assert not list(client_root.glob('**/*.server.json')), 'Client created a local world'
                    expected = {'waiting', 'local-return'} if kind == 'wait' else (
                        {'new-server-world', 'server-options', 'server-form', 'server-world', 'local-library'}
                        if kind == 'create' else {'server-world', 'local-library'})
                    assert set(report['images']) == expected
                    for name in report['images'].values():
                        source = ROOT / 'validation' / name
                        with Image.open(source) as image:
                            assert image.size == (1180, 720)
                            assert len(image.convert('RGB').getcolors(1_000_000) or []) > 100
                        shutil.copy2(source, case / name)
                    if kind != 'wait':
                        saved = json.loads((world_root / 'dedicated.server.json').read_bytes())
                        assert saved['seed'] == 1552 and saved['survival']
                        assert saved['world_settings']['WorldName'] == 'Shared Realm'
                        assert saved['world_settings']['GameMode'] == 2
                        assert not saved['world_settings']['IsFriendlyFireEnabled']
                        assert len(saved['players']) == 1, 'Rejoin lost the original resume identity'
                        assert saved['local_owner'] is None
                    else:
                        assert not (server_root / 'dedicated.server.json').exists()
                    shutil.copy2(report_path, case / 'report.json')
                    row = dict(locale=locale, kind=kind, screenshots=len(report['images']))
                    cases.append(row)
                    print(row, flush=True)
                finally:
                    if previous is not None:
                        report_path.write_bytes(previous)
            finally:
                if owner:
                    owner.close()
                # Clients have already requested and acknowledged their save
                # before leaving. These private fixture processes may now stop.
                server.kill()
                server.wait(timeout=5)
assert hashlib.sha256(binary.read_bytes()).hexdigest() == sha
(output / 'report.json').write_text(json.dumps(dict(binary_sha256=sha, cases=cases), indent=2) + '\n', encoding='utf8')
