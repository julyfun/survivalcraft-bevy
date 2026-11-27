"""Run the production server on a private ordinary-save copy, without joining."""
import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time
from protocol_version import VERSION


def gameplay(value):
    result = copy.deepcopy(value)
    result.pop('tick')
    for player in result['players'].values():
        player['view'].pop('acknowledged')
        player['view'].pop('poking', None)  # Transient server view; source miner does not save it.
        player['view'].pop('dig_time', None)
    for actor in list(result['players'].values()) + result['creatures']:
        body = actor.get('body')
        if body and body['profile'].get('ladder') == 0:
            body['profile'].pop('ladder')  # Only the newly decoded old-save default.
    result['blast']['state'].pop('next_debris', None)
    if result['blast']['state'].get('material_audio') is None:
        result['blast']['state'].pop('material_audio', None)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--source', type=Path, required=True)
    parser.add_argument('--save-dir', type=Path, required=True)
    parser.add_argument('--output', type=Path, default=Path('validation/block-debris-ordinary-save-report.json'))
    args = parser.parse_args()
    args.save_dir.mkdir(parents=True, exist_ok=True)
    destination = args.save_dir/args.source.name
    assert not destination.exists(), 'Use a fresh isolated save directory'
    # Copy one complete atomically replaced save. Never touch the original.
    raw = args.source.read_bytes()
    baseline = json.loads(raw)
    assert baseline['seed'] == 9217 and not baseline['flat'] and baseline['survival']
    destination.write_bytes(raw)
    records = []
    last_tick = baseline['tick']
    with (args.save_dir/'server.log').open('w', encoding='utf-8') as log:
        proc = subprocess.Popen([str(args.binary.resolve()), '--server', '127.0.0.1:0',
                                 '--server-ticks', '930', '--seed', '9217',
                                 '--save-dir', str(args.save_dir.resolve())],
                                stdout=log, stderr=subprocess.STDOUT,
                                creationflags=subprocess.CREATE_NO_WINDOW if os.name == 'nt' else 0)
        deadline = time.monotonic()+50
        while time.monotonic() < deadline:
            data = json.loads(destination.read_bytes())
            assert gameplay(data) == gameplay(baseline), 'Existing gameplay changed'
            if data['tick'] != last_tick:
                assert data['blast']['state']['next_debris'] == 1
                records.append(dict(tick=data['tick'], elapsed=data['elapsed']))
                last_tick = data['tick']
            if proc.poll() is not None:
                break
            time.sleep(.04)
        else:
            proc.terminate()
            raise AssertionError('Private server exceeded its bounded run')
        assert proc.returncode == 0
    assert len(records) >= 2 and any(b['tick']-a['tick'] == 450 for a, b in zip(records, records[1:]))
    # The paused original may save transport acknowledgements concurrently.
    original_after = json.loads(args.source.read_bytes())
    assert gameplay(original_after) == gameplay(baseline)
    report = dict(protocol=VERSION, actual_production_server=True, private_save_copy=True,
                  original_gameplay_unchanged=True, original_copy_sha256=hashlib.sha256(raw).hexdigest(),
                  autosaves=records, elapsed_preserved=baseline['elapsed'], edits_preserved=len(baseline['edits']),
                  gameplay_differences=[], allowed_transport_fields=['tick', 'players.*.view.acknowledged'],
                  allowed_new_default_fields=['blast.state.next_debris', 'blast.state.material_audio', 'players.*.view.poking', 'players.*.view.dig_time', 'players.*.body.profile.ladder', 'creatures.*.body.profile.ladder'], new_debris_counter=1)
    args.output.write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
    print(json.dumps(report, indent=2))


if __name__ == '__main__':
    main()
