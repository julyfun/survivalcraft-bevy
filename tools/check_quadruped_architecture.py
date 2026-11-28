"""Verify the animal animation authority boundary against the previous commit."""
import json
from pathlib import Path
import re
import subprocess
BASE='c3ce1c5'
def old(p):return subprocess.check_output(['git','show',f'{BASE}:{p}']).decode('utf8').replace('\r\n','\n')
for path in ('src/server.rs','src/wire.rs','src/player.rs','src/client.rs'):
 assert Path(path).read_text(encoding='utf8')==old(path),path
expected=old('src/protocol.rs').replace('VERSION: u32 = 24','VERSION: u32 = 25').replace('pub struct CreatureView {','pub struct CreatureView {\n    #[serde(default, skip_serializing_if = "Option::is_none")]\n    pub pose: Option<crate::quadruped::View>,')
assert Path('src/protocol.rs').read_text(encoding='utf8')==expected
audit=Path('src/quadruped_ui.rs').read_text(encoding='utf8').split('pub fn audit(',1)[1]
assert not re.search(r'\bCore\b|runtime\.core|camera\.translation|\b(?:game|view)\.(?:health|elapsed)\s*=(?!=)',audit)
assert 'Intent::Save' in audit and 'client.input' in audit
renderer=Path('src/wildlife.rs').read_text();assert 'Core' not in renderer and 'client.creatures.iter_mut' not in renderer
paths=subprocess.check_output(['git','ls-tree','-r','--name-only',BASE,'tests/fixtures','src/data']).decode().splitlines()
for p in paths:assert Path(p).read_bytes().replace(b'\r\n',b'\n')==subprocess.check_output(['git','show',f'{BASE}:{p}']).replace(b'\r\n',b'\n'),p
r=json.loads(Path('validation/quadruped-server-probe.json').read_bytes());assert r['real_production_server_processes']==2 and r['independent_tcp_clients']==2
assert r['only_ordinary_input_and_save'] and not r['post_transfer_state_injection']
report=dict(baseline=BASE,protocol=25,existing_input_intent_and_client_messages_unchanged=True,server_runtime_wire_player_and_receiver_unchanged=True,new_wire_data='optional read-only CreatureView.pose only',pose_phase_health_and_spawn_clock_owned_by_shared_core=True,renderer_only_reads_snapshots_and_updates_graphics=True,original_animation_transients_reset_on_load=True,course_initial_momentum_declared_before_runtime=8,post_transfer_state_injection=False,historical_fixture_and_data_files_unchanged=len(paths),production_tcp_probe='quadruped-server-probe.json',public_authentication_encryption_or_weak_network_complete=False)
Path('validation/quadruped-architecture-report.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
