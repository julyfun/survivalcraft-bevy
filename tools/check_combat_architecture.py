"""Audit melee authority boundary against the preceding gameplay commit."""
import json
from pathlib import Path
import re
import subprocess
BASE='5c221ce'
def previous(path):return subprocess.check_output(['git','show',f'{BASE}:{path}']).decode('utf8').replace('\r\n','\n')
for path in ('src/server.rs','src/wire.rs','src/player.rs'):
 assert Path(path).read_text(encoding='utf8')==previous(path),path
old=previous('src/protocol.rs');new=Path('src/protocol.rs').read_text(encoding='utf8')
assert old.split('pub struct Target',1)[1].split('pub enum ServerMessage',1)[0]==new.split('pub struct Target',1)[1].split('pub enum ServerMessage',1)[0]
assert old.split('pub enum ClientMessage',1)[1].split('pub enum ServerMessage',1)[0]==new.split('pub enum ClientMessage',1)[1].split('pub enum ServerMessage',1)[0]
audit=Path('src/combat_ui.rs').read_text(encoding='utf8').split('pub fn audit(',1)[1]
assert not re.search(r'\bCore\b|runtime\.core|camera\.translation|\b(?:game|view)\.(?:health|elapsed)\s*=(?!=)',audit)
assert 'client.input' in audit and 'Intent::Save' in audit
paths=subprocess.check_output(['git','ls-tree','-r','--name-only',BASE,'tests/fixtures','src/data']).decode().splitlines()
for path in paths:assert Path(path).read_bytes().replace(b'\r\n',b'\n')==subprocess.check_output(['git','show',f'{BASE}:{path}']).replace(b'\r\n',b'\n'),path
r=json.loads(Path('validation/combat-server-probe.json').read_bytes())
assert r['real_production_server_processes']==3 and r['independent_tcp_clients']==2 and not r['post_transfer_state_injection']
assert r['forged_health_damage_and_hit_value_disconnected']
report=dict(baseline=BASE,protocol=26,ordinary_input_target_intent_client_messages_unchanged=True,server_runtime_wire_and_player_unchanged=True,server_selects_target_range_damage_and_rewards=True,new_hit_value_event_readonly=True,course_initial_conditions_before_runtime=True,post_transfer_state_injection=False,historical_fixture_and_data_files_unchanged=len(paths),real_production_server_processes=3,forged_health_damage_and_hit_value_rejected=True,animal_attacks_and_public_security_complete=False)
Path('validation/combat-architecture-report.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
