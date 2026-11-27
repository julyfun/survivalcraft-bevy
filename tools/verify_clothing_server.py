"""Independent two-TCP wardrobe probe against the isolated production server."""
from protocol_version import VERSION
import argparse
import json
import socket
import time
from pathlib import Path

p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--address', required=True)
p.add_argument('--save', required=True, type=Path)
p.add_argument('--output', type=Path, default=Path('validation/clothing-server-probe.json'))
a = p.parse_args()
assert a.save.name == 'survival-clothing-course-42.server.json', 'Use --clothing-course'
stored = json.loads(a.save.read_bytes())
owner = stored['players'][str(stored['local_owner'])]
host, port = a.address.rsplit(':', 1)


class Peer:
    def __init__(self, token=None):
        self.s = socket.create_connection((host, int(port)), timeout=4)
        self.s.settimeout(.004)
        self.buffer = b''
        self.you = None
        self.others = []
        self.tick = self.seq = 0
        self.results = {}
        self.saved = False
        self.send({'Hello': dict(version=VERSION, name='Wardrobe probe', token=token)})

    def send(self, value):
        raw = json.dumps(value, separators=(',', ':')).encode()
        self.s.sendall(len(raw).to_bytes(4, 'little') + raw)

    def receive(self):
        try:
            raw = self.s.recv(1024 * 1024)
            assert raw, 'Disconnected'
            self.buffer += raw
        except socket.timeout:
            pass
        while len(self.buffer) >= 4:
            n = int.from_bytes(self.buffer[:4], 'little')
            assert n <= 2 * 1024 * 1024
            if len(self.buffer) < n + 4:
                break
            message = json.loads(self.buffer[4:n + 4])
            self.buffer = self.buffer[n + 4:]
            if 'Welcome' in message:
                w = message['Welcome']
                assert w['version'] == VERSION and w['survival'] and w['flat'] and w['seed'] == 42
                self.you, self.tick = w['you'], w['tick']
                self.seq = self.you['acknowledged']
            elif 'Snapshot' in message:
                s = message['Snapshot']
                self.you, self.tick, self.others = s['you'], s['tick'], s['others']
            elif 'Result' in message:
                r = message['Result']
                self.results[r['sequence']] = r
            elif 'Saved' in message:
                self.saved = True
            elif 'Error' in message:
                raise RuntimeError(message['Error'])

    def command(self, intent, accepted=True):
        self.seq += 1
        seq = self.seq
        self.send({'Command': dict(sequence=seq, tick=self.tick, intent=intent)})
        wait(lambda: seq in self.results and self.you['acknowledged'] >= seq)
        assert self.results[seq]['accepted'] is accepted, self.results[seq]

    def slot(self, index):
        if index >= 48:
            layer = self.you['clothes']['layers'][index - 48]
            return dict(value=layer[-1] if layer else 0, count=int(bool(layer)))
        slot = self.you['inventory']['slots'][index]
        return slot if slot['count'] else dict(value=0, count=0)

    def move(self, source, target, split=False):
        return {'ClothingMove': {
            'from': source, 'to': target, 'source': self.slot(source),
            'target': self.slot(target), 'single': False, 'split': split}}

    def close(self):
        self.send('Goodbye')
        self.s.close()


first, second = Peer(owner['token']), Peer()


def wait(predicate, timeout=8):
    end = time.monotonic() + timeout
    while not predicate():
        assert time.monotonic() < end, 'Wardrobe probe timed out'
        first.receive()
        second.receive()


wait(lambda: first.you is not None and second.you is not None)
idle = {'Input': dict(target=None, axes=[0., 0., 0.], yaw=0., pitch=0., jump=False,
                      toggle_flight=False, toggle_crouch=False, dig=False,
                      use_item=False, selected=0, active=False)}
first.command(idle)
second.command(idle)
before = first.you['clothes']
equip = first.move(0, 51)
first.command(equip)
worn = first.you['clothes']
assert len(worn['layers'][1]) == len(before['layers'][1]) + 1
assert worn['insulation'] > before['insulation'] and worn['movement'] < before['movement']
wait(lambda: any(v['id'] == first.you['id'] and v['clothes'] == worn for v in second.others))
first.command(equip, accepted=False)
first.command(first.move(1, 49), accepted=False)
first.command(first.move(2, 49, split=True), accepted=False)
first.command(first.move(16, 49))
assert first.you['clothes']['layers'] == before['layers']
assert first.slot(16) == dict(value=203 | (6 << 14), count=1)
first.command(first.move(4, 48))
assert first.you['clothes']['density'] > before['density']
first.command(first.move(16, 48))
final = first.you['clothes']
wait(lambda: any(v['id'] == first.you['id'] and v['clothes'] == final for v in second.others))
first.saved = False
first.command('Save')
wait(lambda: first.saved)
saved = json.loads(a.save.read_bytes())['players'][str(first.you['id'])]
assert saved['clothing']['layers'] == final['layers']
assert saved['clothing']['density'] == final['density']
assert saved['view']['inventory'] == first.you['inventory']
report = dict(protocol=VERSION, production_server_app=True, two_tcp_peers=True,
              metadata_body_part=True, observer_sees_layers=True,
              stale_move_rejected=True, invalid_inner_layer_rejected=True,
              split_does_not_process_clothing=True, empty_source_drag_undresses=True,
              coat_conserved=True, chain_mail_adds_density=True,
              clothes_and_inventory_saved=True)
a.output.write_text(json.dumps(report, indent=2) + '\n', encoding='utf-8')
print(json.dumps(report, indent=2))
first.close()
second.close()
