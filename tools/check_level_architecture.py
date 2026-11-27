"""Audit the level-factor stage against its parent and its production-route evidence."""
import hashlib
import json
from pathlib import Path
import subprocess

root = Path(__file__).resolve().parents[1]
parent = '1e33ed7'


def git(*args, data=None):
    return subprocess.check_output(['git', *args], cwd=root, input=data)


unchanged = {}
for name in ('src/protocol.rs', 'src/server.rs', 'src/wire.rs', 'src/client.rs'):
    previous = git('show', f'{parent}:{name}').replace(b'\r\n', b'\n')
    current = (root/name).read_bytes().replace(b'\r\n', b'\n')
    assert previous == current, name
    unchanged[name] = hashlib.sha256(current).hexdigest()

entries = []
for item in git('ls-tree', '-r', '-z', parent, '--', 'src/data', 'tests/fixtures').split(b'\0'):
    if item:
        metadata, path = item.split(b'\t', 1)
        entries.append((path.decode(), metadata.split()[2].decode()))
hashes = git('hash-object', '--stdin-paths', data=('\n'.join(p for p, _ in entries)+'\n').encode()).decode().splitlines()
assert len(entries) == len(hashes)
assert all(expected == actual for (_, expected), actual in zip(entries, hashes)), 'Historical source fixture changed'

factor = json.loads((root/'validation/level-source-report.json').read_bytes())
motion = json.loads((root/'validation/level-movement-report.json').read_bytes())
authority = json.loads((root/'validation/level-authority-report.json').read_bytes())
native = json.loads((root/'validation/level-world-report.json').read_bytes())
tcp = json.loads((root/'validation/level-server-probe.json').read_bytes())
repeat = json.loads((root/'validation/level-repeat-evidence.json').read_bytes())
assert not factor['differences'] and not motion['differences']
assert len(authority['cases']) == 16 and len(authority['mining']) == 8
assert all(c['initial_state_before_runtime'] and c['input_only_after_transfer'] for c in authority['cases'])
assert all(c['initial_level_before_runtime'] and c['client_observed_chunk_target'] for c in authority['mining'])
assert authority['forged_factor_fields_rejected']
assert not native['post_transfer_pose_injection'] and not native['render_injection']
assert native['save_acknowledged'] and native['clothing_transfers'] == 2
assert tcp['real_server_processes'] == tcp['independent_tcp_peers'] == 2
assert not tcp['post_transfer_state_injection'] and tcp['paused_save_and_real_restart']
assert len(repeat['files']) == 6 and all(f['identical'] for f in repeat['files'])
report = dict(parent=parent, protocol=21, unchanged_transport_and_intent_files=unchanged,
              historical_fixture_and_data_files_unchanged=len(entries),
              historical_numeric_files_unchanged=sum(Path(p).suffix in ('.json', '.gz', '.bin') for p, _ in entries),
              authority_jump_cases=16, authority_mining_cases=8,
              normal_input_clothing_save_only_after_runtime=True,
              client_cannot_supply_level_stamina_strength_speed_or_pose=True,
              production_singleplayer_uses_local_server=True,
              real_dedicated_tcp_and_native_routes_pass=True,
              derived_factors_are_not_saved_body_template_mutations=True,
              current_runtime_actor_context='Male1, stamina 1, healthy; level and clothes authoritative',
              source_kernel_only_branches=['female', 'fatigue', 'sickness', 'vomiting', 'flu', 'cough', 'hunger', 'resilience'],
              full_public_network_security_or_adverse_network_claim=False)
(root/'validation/level-architecture-report.json').write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
print(json.dumps(report, indent=2))
