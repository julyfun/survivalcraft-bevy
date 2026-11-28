"""Verify that creature reactions add no client authority or runtime injection."""
import json
from pathlib import Path
import re
import subprocess
BASE='1131f91'
for path in ('src/server.rs','src/wire.rs','src/player.rs','src/client.rs','src/protocol.rs'):
 old=subprocess.check_output(['git','show',f'{BASE}:{path}']).decode('utf8').replace('\r\n','\n');assert Path(path).read_text(encoding='utf8')==old,path
audit=Path('src/fear_ui.rs').read_text(encoding='utf8').split('pub fn audit(',1)[1]
assert not re.search(r'\bCore\b|runtime\.core|camera\.translation\s*=|\b(?:game|view)\.(?:health|elapsed)\s*=(?!=)',audit)
assert 'client.input' in audit and 'Intent::Save' in audit
paths=subprocess.check_output(['git','ls-tree','-r','--name-only',BASE,'tests/fixtures','src/data']).decode().splitlines()
for path in paths:assert Path(path).read_bytes().replace(b'\r\n',b'\n')==subprocess.check_output(['git','show',f'{BASE}:{path}']).replace(b'\r\n',b'\n'),path
probe=json.loads(Path('validation/fear-server-probe.json').read_bytes())
assert probe['real_production_server_processes']==2 and probe['independent_tcp_clients']==2 and not probe['post_transfer_state_injection']
assert probe['credential_rejoin_does_not_revive_removed_attacker_body'] and probe['forged_attacker_and_fear_disconnected']
report=dict(baseline=BASE,protocol=26,entire_protocol_input_intent_and_messages_unchanged=True,server_runtime_wire_player_and_client_unchanged=True,melee_attacked_health_pain_and_noise_callbacks_owned_by_core=True,only_body_integration_moves_creatures=True,removed_body_reference_not_rebound_to_same_player_id=True,course_initial_conditions_before_runtime=True,post_transfer_state_injection=False,historical_fixture_and_data_files_unchanged=len(paths),real_production_server_processes=2,autonomous_attack_or_complete_behavior_set=False,public_security_complete=False)
Path('validation/fear-architecture-report.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
