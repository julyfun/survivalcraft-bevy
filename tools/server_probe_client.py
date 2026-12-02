"""Ordinary framed-JSON client for independent production server probes."""
import json
import socket
import time
from protocol_version import VERSION


class Peer:
    def __init__(self, address, token=None):
        self.socket = socket.create_connection(address, timeout=4)
        self.socket.settimeout(.004)
        self.buf = b''
        self.seq = self.tick = 0
        self.welcome = self.view = None
        self.results, self.chunks, self.lights = {}, {}, {}
        self.result_reasons = {}
        self.sleep_notices = []
        self.snapshots = []
        self.effects = []
        self.material_sounds = []
        self.hit_values = []
        self.saved = False
        self.saved_ticks = []
        self.physiology_notices = []
        self.world_resets = []
        self.moving = None
        self.moving_frames = {}
        self.send({'Hello': dict(version=VERSION, name='Protocol probe', token=token)})

    def send(self, value):
        raw = json.dumps(value, separators=(',', ':')).encode()
        self.socket.sendall(len(raw).to_bytes(4, 'little')+raw)

    def read(self):
        try:
            raw = self.socket.recv(1024*1024)
            if not raw:
                raise AssertionError('Unexpected TCP disconnect')
            self.buf += raw
        except socket.timeout:
            pass
        while len(self.buf) >= 4:
            n = int.from_bytes(self.buf[:4], 'little')
            assert n <= 16*1024*1024
            if len(self.buf) < n+4:
                break
            message = json.loads(self.buf[4:n+4])
            self.buf = self.buf[n+4:]
            assert 'Error' not in message, message
            if 'WorldReset' in message:
                self.world_resets.append(message['WorldReset'])
                self.chunks.clear()
                self.lights.clear()
                self.moving = None
                self.moving_frames.clear()
            if 'MovingBlocks' in message:
                self.moving = message['MovingBlocks']
                self.moving_frames[self.moving['tick']] = self.moving
            if 'Welcome' in message:
                self.welcome = self.view = message['Welcome']
                assert self.welcome['version'] == VERSION
                self.seq = self.welcome['you']['acknowledged']
            if 'Snapshot' in message:
                self.view = message['Snapshot']
                self.snapshots.append(self.view)
            if self.view:
                self.tick = self.view['tick']
            if 'BlastEffect' in message:
                self.effects.append(message['BlastEffect'])
            if 'MaterialSound' in message:
                self.material_sounds.append(message['MaterialSound'])
            if 'HitValue' in message:
                self.hit_values.append(message['HitValue'])
            if 'Chunk' in message:
                chunk = message['Chunk']
                self.chunks[tuple(chunk['key'])] = chunk
                self.lights.pop(tuple(chunk['key']), None)
            if 'ChunkLight' in message:
                light = message['ChunkLight']; key = tuple(light['key'])
                assert light['revision'] > 0 and len(light['shafts']) == 256
                assert all(n > 0 and 0 <= v <= 15 for n, v in light['runs'])
                assert sum(n for n, _ in light['runs']) == 65536
                physical = self.chunks.get(key)
                if physical and physical['revision'] == light['terrain_revision'] and self.lights.get(key, {}).get('revision', 0) < light['revision']:
                    self.lights[key] = light
            if 'Result' in message:
                result = message['Result']
                self.results[result['sequence']] = result['accepted']
                self.result_reasons[result['sequence']] = result['reason']
            if 'Saved' in message:
                self.saved = True
                self.saved_ticks.append(message['Saved']['tick'])
            if 'SleepNotice' in message:
                self.sleep_notices.append(message['SleepNotice'])
            if 'PhysiologyNotice' in message:
                self.physiology_notices.append(message['PhysiologyNotice'])

    def command(self, intent):
        self.seq += 1
        self.send({'Command': dict(sequence=self.seq, tick=self.tick, intent=intent)})
        return self.seq

    def input(self, axes=(0, 0, 0), active=False, jump=False, yaw=0):
        return self.command({'Input': dict(target=None, axes=axes, yaw=yaw, pitch=0,
                            jump=jump, toggle_flight=False, toggle_crouch=False,
                            dig=False, use_item=False, selected=0, active=active)})

    @property
    def you(self):
        return self.view['you']

    @property
    def position(self):
        return self.you['position']

    def close(self):
        self.send('Goodbye')
        self.socket.close()


def wait(peers, predicate, timeout=5):
    deadline = time.monotonic()+timeout
    while time.monotonic() < deadline:
        for peer in peers:
            peer.read()
        if predicate():
            return
        time.sleep(.003)
    raise AssertionError('Level TCP probe timed out')
