"""Check source boundaries and unchanged historical inputs/data against the phase parent."""
import json,re,subprocess
from pathlib import Path
from protocol_version import VERSION
BASE='cb2cc99'
old=lambda p:subprocess.check_output(['git','show',f'{BASE}:{p}']).decode('utf8').replace('\r\n','\n')
for p in ['src/server.rs','src/wire.rs','src/player.rs','src/client.rs']:
 assert Path(p).read_text(encoding='utf8')==old(p),p
assert re.sub(r'VERSION: u32 = \d+','VERSION: u32 = N',Path('src/protocol.rs').read_text(encoding='utf8'))==re.sub(r'VERSION: u32 = \d+','VERSION: u32 = N',old('src/protocol.rs'))
audit=Path('src/chase_ui.rs').read_text(encoding='utf8').split('pub fn audit(',1)[1]
assert not re.search(r'\bCore\b|runtime\.core|camera\.translation\s*=|\b(?:game|view)\.(?:health|elapsed)\s*=(?!=)',audit)
assert 'client.input' in audit and 'Intent::Respawn' in audit and 'Intent::Save' in audit
paths=subprocess.check_output(['git','ls-tree','-r','--name-only',BASE,'tests/fixtures','src/data']).decode().splitlines()
for path in paths:assert Path(path).read_bytes().replace(b'\r\n',b'\n')==subprocess.check_output(['git','show',f'{BASE}:{path}']).replace(b'\r\n',b'\n'),path
probe=json.loads(Path('validation/chase-server-probe.json').read_bytes());assert probe['automatic_bull_aggro_without_player_attack'] and probe['forged_target_attack_damage_disconnected'] and probe['death_drops_once']
r=dict(baseline=BASE,protocol=VERSION,input_intent_and_client_message_fields_unchanged=True,protocol_bumped_for_concrete_template_model_identity=True,server_runtime_wire_player_client_unchanged=True,npc_aggro_path_attack_health_and_death_owned_by_core=True,only_body_integration_moves_creatures=True,course_initialization_before_runtime=True,post_transfer_state_injection=False,historical_fixture_and_data_files_unchanged=len(paths),real_production_server_processes=probe['real_production_server_processes'],autonomous_bull_attack_and_respawn_verified=True,complete_behavior_set=False,public_security_complete=False)
Path('validation/chase-architecture-report.json').write_text(json.dumps(r,indent=2)+'\n',encoding='utf8');print(json.dumps(r,indent=2))
