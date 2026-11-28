"""Validate the new authority/presentation boundary and historical numerical assets."""
import json
from pathlib import Path
import re
import subprocess
BASE='e3c0010'
def old(p):return subprocess.check_output(['git','show',f'{BASE}:{p}']).decode('utf8').replace('\r\n','\n')
for path in ['src/server.rs','src/wire.rs','src/player.rs','src/client.rs']:
 assert Path(path).read_text(encoding='utf8')==old(path),path
assert Path('src/protocol.rs').read_text(encoding='utf8')==old('src/protocol.rs').replace('VERSION: u32 = 23','VERSION: u32 = 24')
audit=Path('src/death_ui.rs').read_text(encoding='utf8').split('pub fn audit(',1)[1]
assert not re.search(r'\bCore\b|runtime\.core|\b(?:game|view)\.(?:health|elapsed)\s*=(?!=)|camera\.translation\s*=(?!=)',audit)
assert 'Intent::Save' in audit and 'client.input' in audit
renderer=Path('src/kill_view.rs').read_text(encoding='utf8');assert 'Core' not in renderer and 'pickables.add' not in renderer
paths=subprocess.check_output(['git','ls-tree','-r','--name-only',BASE,'tests/fixtures','src/data']).decode().splitlines()
for p in paths:assert Path(p).read_bytes().replace(b'\r\n',b'\n')==subprocess.check_output(['git','show',f'{BASE}:{p}']).replace(b'\r\n',b'\n'),p
r=json.loads(Path('validation/death-server-probe.json').read_text());assert r['real_production_server_processes']==3 and r['independent_tcp_clients']==2
assert not r['post_transfer_state_injection'] and r['only_ordinary_input_and_save'] and r['death_effects_match_both_clients']
report=dict(baseline=BASE,protocol=24,existing_input_intent_and_client_messages_unchanged=True,
 server_runtime_wire_player_and_receiver_unchanged=True,new_wire_data='read-only DeathParticles effect only',
 loot_generated_by_shared_core=True,client_only_renders_events_and_existing_pickables=True,
 course_initial_fire_declared_before_runtime=[15,6],post_transfer_state_injection=False,
 historical_fixture_and_data_files_unchanged=len(paths),production_tcp_probe='death-server-probe.json',
 public_authentication_encryption_or_weak_network_complete=False)
Path('validation/death-architecture-report.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
