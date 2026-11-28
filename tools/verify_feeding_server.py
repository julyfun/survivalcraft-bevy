"""Two ordinary TCP clients, private production servers and exact-file restarts."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import time
from server_probe_client import Peer, wait
from protocol_version import VERSION

ROOT = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary', type=Path, required=True)
p.add_argument('--save-dir', type=Path, required=True)
a = p.parse_args()
binary, directory = a.binary.resolve(), a.save_dir.resolve()
directory.mkdir(parents=True, exist_ok=True)
env = os.environ.copy()
rustc = Path(subprocess.check_output(['rustup', 'which', 'rustc'], text=True).strip())
env['PATH'] = os.pathsep.join([str(binary.parent/'deps'), str(rustc.parent), env.get('PATH', '')])
peers, processes, logs, cases = [], [], [], []


def start(args, label, reload=False):
    path = directory/f'{label}.log'
    log = path.open('w', encoding='utf8')
    logs.append(log)
    proc = subprocess.Popen([str(binary), '--server', '127.0.0.1:0', '--server-ticks',
                             str(120 if reload else 300), *args], cwd=ROOT, env=env,
                            stdout=log, stderr=subprocess.STDOUT,
                            creationflags=subprocess.CREATE_NO_WINDOW if os.name == 'nt' else 0)
    processes.append(proc)
    end = time.monotonic()+15
    while time.monotonic() < end:
        text = path.read_text(encoding='utf8')
        assert proc.poll() is None, text
        match = re.search(r'Authoritative server listening on 127\.0\.0\.1:(\d+)', text)
        if match:
            return proc, ('127.0.0.1', int(match[1]))
        time.sleep(.02)
    raise AssertionError('Feeding server startup timeout')


def command(peer, intent, accepted=True):
    seq = peer.command(intent)
    wait(peers, lambda: seq in peer.results and peer.you['acknowledged'] >= seq)
    assert peer.results[seq] is accepted, (kind, intent, peer.results.get(seq))


def input_value(active=False, use=False, pitch=-.3):
    return {'Input': dict(target=None, axes=[0, 0, 0], yaw=0, pitch=pitch, jump=False,
                          toggle_flight=False, toggle_crouch=False, dig=False,
                          use_item=use, selected=0, active=active)}


def connect(address, tokens):
    peers.extend(Peer(address, token) for token in tokens)
    wait(peers, lambda: all(p.welcome for p in peers))
    for peer in peers:
        command(peer, input_value())
    return peers


def close(proc):
    for peer in peers:
        peer.close()
    peers.clear()
    assert proc.wait(timeout=18) == 0


def save_now(owner, path):
    count = len(owner.saved_ticks)
    command(owner, 'Save')
    wait(peers, lambda: len(owner.saved_ticks) > count)
    return json.loads(path.read_bytes())


try:
    for kind in ['cooked', 'milk', 'soup', 'full', 'creative', 'sick', 'rejection']:
        private = directory/kind
        private.mkdir()
        mode = 'creative' if kind == 'creative' else 'survival'
        path = private/f'{mode}-feeding-{kind}-42.server.json'
        proc, address = start(['--feeding-course', kind, '--save-dir', str(private)], kind)
        initial = json.loads(path.read_bytes())
        owner_id = str(initial['local_owner'])
        observer_id = next(i for i in initial['players'] if i != owner_id)
        tokens = [initial['players'][i]['token'] for i in [owner_id, observer_id]]
        owner, observer = connect(address, tokens)
        index = 0 if kind == 'creative' else 10
        before = owner.you['inventory']['slots'][index].copy()
        food = owner.you['food']
        command(owner, input_value(True, True))
        command(owner, input_value())
        assert owner.you['inventory']['slots'][index] == before
        if kind != 'creative':
            assert owner.you['food'] <= food
        target = dict(value=owner.you['clothes']['layers'][1][-1], count=1)

        def feed(single=True, split=False, source=before):
            return {'ClothingMove': dict(from_=index, to=49, source=source,
                                        target=target, single=single, split=split)}

        def request(**kwargs):
            value = feed(**kwargs)
            value['ClothingMove']['from'] = value['ClothingMove'].pop('from_')
            return value

        command(owner, request(split=True), False)
        if kind == 'creative':
            command(owner, request(single=False))
            assert owner.you['inventory']['slots'][index] == before
        command(owner, request())
        rejected = kind in ['full', 'rejection']
        after = owner.you['inventory']['slots'][index].copy()
        if rejected:
            expected_notice = {'Food': 'Full' if kind == 'full' else 'TooSick'}
            wait(peers, lambda: expected_notice in owner.physiology_notices)
            assert after == before
        else:
            if kind in ['milk', 'soup', 'creative']:
                assert after['value'] == 90 and after['count'] == before['count']
            else:
                assert after == dict(value=89, count=before['count']-1)
            wait(peers, lambda: all(any('/HumanEat/' in s['name'] for s in p.material_sounds) for p in peers))
            eat = [next(s for s in p.material_sounds if '/HumanEat/' in s['name']) for p in peers]
            assert eat[0]['id'] == eat[1]['id'] and eat[0]['name'] == eat[1]['name']
            assert eat[0]['pitch'] == eat[1]['pitch'] and eat[0]['at'] == eat[1]['at']
            assert eat[0]['volume'] >= eat[1]['volume'] > 0
            command(owner, request(), False)
        wait(peers, lambda: any(p['id'] == int(owner_id) and p['food'] == owner.you['food']
                               and p.get('sickness') == owner.you.get('sickness')
                               and all(s['count'] == 0 for s in p['inventory']['slots'])
                               for p in observer.view['others']))
        puke = green = forced = injury = False
        if kind == 'sick':
            health = owner.you['health']
            end, heartbeat = time.monotonic()+5, 0
            while time.monotonic() < end:
                if time.monotonic() >= heartbeat:
                    owner.command(input_value(True, pitch=1.2))
                    heartbeat = time.monotonic()+.1
                for peer in peers:
                    peer.read()
                s = owner.you.get('sickness') or {}
                puke |= s.get('puking', False)
                green |= s.get('greenout', 0) > .3
                forced |= s.get('puking', False) and owner.you['pitch'] < 0
                injury |= owner.you['health'] < health-.05
                if puke and green and forced and injury and s.get('puking'):
                    break
                time.sleep(.003)
            assert puke and green and forced and injury, (owner.you, puke, green, forced, injury)
            for voice in ['MaleMoan', 'MalePuke']:
                assert all(any('/'+voice+'/' in s['name'] for s in p.material_sounds) for p in peers), voice
            command(owner, input_value())
        saved = save_now(owner, path)
        actor = saved['players'][owner_id]
        assert actor['food_statistics'] == dict(eaten=0 if rejected else 1,
                                               sick=1 if kind == 'sick' else 0,
                                               puked=1 if kind == 'sick' else 0)
        assert actor['view']['inventory']['slots'][index] == after
        if kind == 'sick':
            assert set(actor['sickness']) == {'duration'} and actor['sickness']['duration'] > 890
        audio = saved['blast'].get('material_audio')
        close(proc)
        proc, address = start(['--load-save', str(path)], kind+'-reload', True)
        owner, observer = connect(address, tokens)
        assert owner.you['inventory']['slots'][index] == after
        s = owner.you.get('sickness')
        if s:
            assert not s['puking'] and s['greenout'] == 0 and s['look_order'] is None
        reloaded = save_now(owner, path)
        assert reloaded['players'][owner_id]['food_statistics'] == actor['food_statistics']
        assert reloaded['blast'].get('material_audio') == audio
        if kind == 'sick':
            assert reloaded['players'][owner_id]['sickness'] == actor['sickness']
        close(proc)
        cases.append(dict(kind=kind, TCP_peers=2, held_RMB_does_not_eat=True,
                          split_does_not_feed=True, stale_source_rejected=not rejected,
                          source_bucket_semantics=True, typed_rejection=rejected,
                          server_selected_sound_shared=not rejected,
                          observer_inventory_redacted=True, puke=puke, greenout=green,
                          forced_pitch=forced, delayed_injury=injury,
                          exact_file_restart_credentials_statistics_rng=True,
                          disease_transients_reset=True))
        print(f'Verified production feeding: {kind}', flush=True)
    report = dict(protocol=VERSION, binary_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),
                  real_server_processes=len(processes), cases=cases,
                  post_runtime_actor_inventory_or_pose_injection=False)
    (ROOT/'validation/feeding-server-probe.json').write_text(json.dumps(report, indent=2)+'\n', encoding='utf8')
    print(json.dumps(report, indent=2))
finally:
    for peer in peers:
        try:
            peer.close()
        except OSError:
            pass
    for proc in processes:
        if proc.poll() is None:
            proc.wait(timeout=18)
    for log in logs:
        log.close()
