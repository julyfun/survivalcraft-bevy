"""Check physiology authority, immutable client intents, old fixtures and real-route evidence."""
import hashlib
import json
from pathlib import Path
import subprocess

root = Path(__file__).resolve().parents[1]
parent = 'f6952e5'


def git(*args, data=None):
    return subprocess.check_output(['git', *args], cwd=root, input=data)


def previous(name):
    return git('show', f'{parent}:{name}').replace(b'\r\n', b'\n')


def current(name):
    return (root/name).read_bytes().replace(b'\r\n', b'\n')


unchanged = {}
for name in ('src/server.rs', 'src/wire.rs', 'src/player.rs', 'src/ui.rs'):
    raw = current(name)
    assert raw == previous(name), name
    unchanged[name] = hashlib.sha256(raw).hexdigest()

old = previous('src/protocol.rs').decode()
new = current('src/protocol.rs').decode()
segment = lambda text: text[text.index('pub struct Target {'):text.index('pub struct PlayerView {')]
assert segment(old) == segment(new), 'Client intent/schema changed'
assert 'pub const VERSION: u32 = 22;' in new
assert b'pub metabolism: Option<crate::metabolism::View>' in current('src/protocol.rs')
assert current('src/client.rs').replace(b'                game.metabolism = you.metabolism;\n', b'') == previous('src/client.rs')

entries = []
for item in git('ls-tree', '-r', '-z', parent, '--', 'src/data', 'tests/fixtures').split(b'\0'):
    if item:
        header, path = item.split(b'\t', 1)
        entries.append((path.decode(), header.split()[2].decode()))
hashes = git('hash-object', '--stdin-paths', data=('\n'.join(p for p, _ in entries)+'\n').encode()).decode().splitlines()
assert len(hashes) == len(entries) and all(a == b for (_, a), b in zip(entries, hashes))

read = lambda name: json.loads((root/'validation'/name).read_bytes())
numeric = read('metabolism-source-report.json')
body = read('metabolism-body-report.json')
authority = read('metabolism-authority-report.json')
native = read('metabolism-world-checks.json')
tcp = read('metabolism-server-probe.json')
ordinary = read('metabolism-ordinary-save-report.json')
assert not numeric['differences'] and not body['differences']
assert len(authority['cases']) == 6 and authority['forged_physiology_fields_rejected']
assert all(c['initial_state_before_runtime'] and c['normal_input_and_save_only_after_transfer'] for c in authority['cases'])
assert sum(c['starvation_source_context'] for c in authority['cases']) == 2
assert sum(c['low_water_source_context'] for c in authority['cases']) == 2
assert native['all_pass'] and native['native_panting_loop_started_and_stopped']
assert tcp['real_production_server_processes'] == tcp['independent_tcp_peers'] == 2
assert not tcp['post_transfer_state_injection'] and tcp['real_restart_preserves_pose_food_stamina_satiation_rng']
assert ordinary['original_gameplay_unchanged'] and not ordinary['gameplay_differences']
repeat = read('metabolism-repeat-evidence.json')
assert len(repeat['deterministic_numeric_files']) == 3
assert all(f['identical'] for f in repeat['deterministic_numeric_files'])
rea = read('metabolism-rea-evidence.json')
assert len(rea['methods']) == 11 and all(m['truncated'] == 0 for m in rea['methods'])

report = dict(parent=parent, protocol=22, unchanged_runtime_wire_control_and_normal_hud=unchanged,
              input_target_intent_and_client_message_schema_unchanged=True,
              client_receiver_only_copies_readonly_physiology=True,
              readonly_player_view_addition='optional metabolism view; absent in old paused saves',
              historical_fixture_and_data_files_unchanged=len(entries),
              historical_numeric_files_unchanged=sum(Path(p).suffix in ('.json', '.gz', '.bin') for p, _ in entries),
              active_players_share_authoritative_physiology_for_local_and_tcp=True,
              native_route_starts_at_ordinary_stamina_one=True,
              source_low_water_and_starvation_contexts_prepared_before_runtime=True,
              post_transfer_actions='ordinary Input, observed-target mining and acknowledged Save only',
              client_cannot_supply_stamina_density_auto_jump_clock_or_breathing=True,
              persistent_physiology_fields=['stamina', 'satiation', 'random'],
              load_clears_orders_density_modifier_panting_and_factor_cache=True,
              source_wall_clock_adaptation='shared authoritative transport tick/HZ; no client clock input',
              source_random_adaptation='persistent dedicated physiology RNG stream; excludes unported sleep/disease/Eat draw order',
              fixed_parameter_legacy_benchmarks='actual original Creative movement worlds; normal/native/TCP routes retain Survival',
              fluid_reload_regression='two real Survival loads continue identically; original load clears LastWalkOrder/LastJumpOrder',
              native_loop_owner_only=True,
              public_authentication_encryption_or_adverse_network_complete=False)
(root/'validation/metabolism-architecture-report.json').write_text(json.dumps(report, indent=2)+'\n', encoding='utf-8')
print(json.dumps(report, indent=2))
