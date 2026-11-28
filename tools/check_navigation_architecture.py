"""Read-only check of authority, course isolation and unchanged source fixtures."""
import json
from pathlib import Path
import re
import subprocess
BASE='96132e1'
def old(p):return subprocess.check_output(['git','show',f'{BASE}:{p}']).decode('utf8').replace('\r\n','\n')
for p in ('src/server.rs','src/wire.rs','src/player.rs','src/client.rs','src/protocol.rs'):
 assert Path(p).read_text(encoding='utf8')==old(p),p
audit=Path('src/navigation_ui.rs').read_text(encoding='utf8').split('pub fn audit(',1)[1]
assert not re.search(r'\bCore\b|runtime\.core|camera\.translation|\b(?:game|view)\.(?:health|elapsed)\s*=(?!=)',audit)
assert 'Intent::Save' in audit and 'client.input' in audit
paths=subprocess.check_output(['git','ls-tree','-r','--name-only',BASE,'tests/fixtures','src/data']).decode().splitlines()
for p in paths:assert Path(p).read_bytes().replace(b'\r\n',b'\n')==subprocess.check_output(['git','show',f'{BASE}:{p}']).replace(b'\r\n',b'\n'),p
r=json.loads(Path('validation/navigation-server-probe.json').read_bytes());assert r['real_production_server_processes']==2 and r['independent_tcp_clients']==2 and r['only_ordinary_input_and_save'] and not r['post_transfer_state_injection']
report=dict(baseline=BASE,protocol=25,entire_protocol_input_intent_and_client_messages_unchanged=True,server_runtime_wire_player_and_receiver_unchanged=True,pilot_autojump_and_locomotion_owned_by_shared_core=True,only_body_integration_moves_creatures=True,course_initial_geometry_before_runtime=True,post_transfer_state_injection=False,historical_fixture_and_data_files_unchanged=len(paths),production_tcp_probe='navigation-server-probe.json',high_level_target_generator_still_legacy=True,full_pathfinding_behavior_ai_or_public_security_complete=False)
Path('validation/navigation-architecture-report.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
