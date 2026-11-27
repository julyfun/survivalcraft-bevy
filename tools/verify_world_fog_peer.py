"""Capture a production host with a real TCP avatar moved only by normal Input."""
from protocol_version import VERSION
import argparse
import json
import os
from pathlib import Path
import socket
import subprocess
import time

ROOT = Path(__file__).resolve().parent.parent
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--executable', type=Path, default=ROOT/'target/dev/debug/survivalcraft-bevy.exe')
parser.add_argument('--port', type=int, default=39183)
args = parser.parse_args()
env = os.environ.copy()
env['PATH'] = str(ROOT/'target/dev/debug/deps') + os.pathsep + env['PATH']
start = time.monotonic()
with (ROOT/'target/world-fog-peer-host.log').open('w') as log:
    proc = subprocess.Popen([str(args.executable.resolve()), '--capture-air-fog-world', '--host', f'127.0.0.1:{args.port}', '--save-dir', str(ROOT/'target/world-fog-peer-course')], cwd=ROOT, env=env, stdout=log, stderr=subprocess.STDOUT, creationflags=subprocess.CREATE_NO_WINDOW if os.name == 'nt' else 0)
    peer = None
    try:
        while peer is None:
            assert time.monotonic()-start < 8 and proc.poll() is None, 'Host failed to start'
            try:
                peer = socket.create_connection(('127.0.0.1',args.port), timeout=.1)
            except (ConnectionRefusedError, socket.timeout):
                time.sleep(.02)
        peer.settimeout(.005)

        def send(message):
            raw=json.dumps(message,separators=(',',':')).encode()
            peer.sendall(len(raw).to_bytes(4,'little')+raw)

        send({'Hello':dict(version=VERSION,name='World fog TCP wardrobe peer',token=None)})
        buffer=b''
        welcome=view=None
        seq=0
        snapshots=0
        next_input=0
        origin=last=None
        while proc.poll() is None:
            assert time.monotonic()-start < 35, 'Host capture timed out'
            try:
                raw=peer.recv(1024*1024)
                if not raw:
                    break
                buffer+=raw
            except socket.timeout:
                pass
            except (ConnectionResetError, ConnectionAbortedError):
                break
            while len(buffer)>=4:
                count=int.from_bytes(buffer[:4],'little')
                assert count<=2*1024*1024
                if len(buffer)<count+4:
                    break
                message=json.loads(buffer[4:count+4]);buffer=buffer[count+4:]
                if 'Welcome' in message:
                    welcome=view=message['Welcome'];seq=view['you']['acknowledged'];origin=view['you']['position']
                    assert welcome['version']==VERSION
                elif 'Snapshot' in message:
                    view=message['Snapshot'];snapshots+=1;last=view['you']['position']
                elif 'Error' in message:
                    raise RuntimeError(message['Error'])
            now=time.monotonic()-start
            if view and now>=next_input:
                seq+=1
                axes=[-.4,0.,-.9] if now<2.4 else [0.,0.,0.]
                try:
                    send({'Command':dict(sequence=seq,tick=view['tick'],intent={'Input':dict(target=None,axes=axes,yaw=0.,pitch=0.,jump=False,toggle_flight=False,toggle_crouch=False,dig=False,use_item=False,selected=0,active=True)})})
                except (BrokenPipeError, ConnectionResetError, ConnectionAbortedError):
                    break
                next_input=now+.04
        proc.wait(timeout=5)
        assert proc.returncode==0
        world=json.loads((ROOT/'validation/air-fog-world-native.json').read_text())
        clothes=world['world_models']['clothing_materials']
        checks={'production_host_and_tcp_welcome':welcome is not None,'ordinary_input_only':True,'replicated_peer_moved':origin is not None and last is not None and sum((a-b)**2 for a,b in zip(origin,last))>1,'received_multiple_snapshots':snapshots>=3,'world_avatar_materials':len(clothes)==2,'avatar_fragment_alpha_fog':all(m['fog_enabled'] and m['layer'][3]==1 for m in clothes),'native_capture_without_uniform_injection':world['native_gpu_capture'] and world['production_authority'] and not world['render_uniform_injection']}
        report={'checks':checks,'protocol':17,'snapshot_count':snapshots,'peer_origin':origin,'peer_final_position':last,'world_clothing_materials':clothes,'scope':'Real TCP Hello/normal Input plus production host/native avatar materials. No credential, actor teleport, snapshot rewrite or render-uniform injection. Explicit isolated server-owned course initial state.'}
        (ROOT/'validation/world-fog-peer-report.json').write_text(json.dumps(report,indent=2)+'\n')
        print(json.dumps(report,indent=2))
        assert all(checks.values()),checks
    finally:
        if peer:
            peer.close()
        if proc.poll() is None:
            proc.terminate()
            proc.wait(timeout=5)
