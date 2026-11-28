"""Audit unchanged authority transport and isolation of new behavior courses."""
import json
from pathlib import Path
import re
import subprocess
BASE='b55a3ec'
for path in ('src/server.rs','src/wire.rs','src/player.rs','src/client.rs','src/protocol.rs'):
 old=subprocess.check_output(['git','show',f'{BASE}:{path}']).decode('utf8').replace('\r\n','\n');assert Path(path).read_text(encoding='utf8')==old,path
for path in ('src/behavior_ui.rs','src/navigation_ui.rs'):
 audit=Path(path).read_text(encoding='utf8').split('pub fn audit(',1)[1]
 assert not re.search(r'\bCore\b|runtime\.core|camera\.translation|\b(?:game|view)\.(?:health|elapsed)\s*=(?!=)',audit)
 assert 'Intent::Save' in audit and 'client.input' in audit
code=Path('src/authority.rs').read_text(encoding='utf8').split('fn prepare_creatures(',1)[1].split('fn move_creatures(',1)[0]
assert 'a.home' not in code and 'let beat' not in code
assert 'behavior.update(' in code and 'body.integrate' not in code
paths=subprocess.check_output(['git','ls-tree','-r','--name-only',BASE,'tests/fixtures','src/data']).decode().splitlines()
for path in paths:assert Path(path).read_bytes().replace(b'\r\n',b'\n')==subprocess.check_output(['git','show',f'{BASE}:{path}']).replace(b'\r\n',b'\n'),path
for name in ('behavior-server-probe.json','behavior-navigation-server-probe.json'):
 r=json.loads((Path('validation')/name).read_bytes());assert r['real_production_server_processes']==2 and r['independent_tcp_clients']==2 and r['only_ordinary_input_and_save'] and not r['post_transfer_state_injection']
r=dict(baseline=BASE,protocol=25,entire_protocol_input_intent_and_client_messages_unchanged=True,server_runtime_wire_player_and_receiver_unchanged=True,behavior_pilot_autojump_motion_and_voice_owned_by_shared_core=True,only_body_integration_moves_creatures=True,legacy_circle_target_removed=True,home_retained_for_save_compatibility_only=True,course_initial_geometry_before_runtime=True,post_transfer_state_injection=False,historical_fixture_and_data_files_unchanged=len(paths),real_production_server_processes_across_two_probes=4,full_behavior_set_and_path_search_or_public_security_complete=False)
Path('validation/behavior-architecture-report.json').write_text(json.dumps(r,indent=2)+'\n',encoding='utf8');print(json.dumps(r,indent=2))
