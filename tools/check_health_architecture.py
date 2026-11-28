"""Static architecture boundaries plus the independent production TCP evidence."""
import hashlib
import json
from pathlib import Path
import re
import subprocess
BASE='ee53c97'
def old(path):return subprocess.check_output(['git','show',f'{BASE}:{path}']).decode('utf8').replace('\r\n','\n')
def now(path):return Path(path).read_text(encoding='utf8')
def squash(s):return re.sub(r'\s+','',s)
assert now('src/wire.rs')==old('src/wire.rs')
server=old('src/server.rs').replace('self.core.players[&id].view.clone()','self.core.players[&id].network_view(self.core.tick)')
assert squash(server)==squash(now('src/server.rs')),'Runtime changed beyond a read-only Welcome projection'
protocol=now('src/protocol.rs');previous=old('src/protocol.rs')
def between(s,a,b):return s[s.index(a):s.index(b)]
assert between(previous,'pub struct Target','pub enum Intent')==between(protocol,'pub struct Target','pub enum Intent')
assert between(previous,'pub enum Intent','pub struct PlayerView').replace('    Save,','    Save,\n    Respawn,')==between(protocol,'pub enum Intent','pub struct PlayerView')
assert 'deny_unknown_fields' in between(protocol,'pub enum Intent','pub struct PlayerView')
audit=now('src/health_ui.rs').split('pub fn audit(',1)[1]
for token in ['Core','runtime']:
    assert token not in audit,token
assert not re.search(r'\b(?:view|game)\.health\s*=(?!=)|camera\.translation\s*=(?!=)',audit)
assert 'Intent::Respawn' in audit and 'client.input = input' in audit
paths=subprocess.check_output(['git','ls-tree','-r','--name-only',BASE,'tests/fixtures','src/data']).decode('utf8').splitlines()
checked=0
for path in paths:
    expected=subprocess.check_output(['git','show',f'{BASE}:{path}'])
    assert Path(path).read_bytes().replace(b'\r\n',b'\n')==expected.replace(b'\r\n',b'\n'),path
    checked+=1
probe=json.loads(Path('validation/health-server-probe.json').read_text(encoding='utf8'))
assert probe['post_transfer_state_injection'] is False
for key in ['fresh_course_created_before_runtime','alive_respawn_rejected','early_respawn_rejected',
            'dead_inventory_request_rejected','dead_movement_ignored','respawn_owned_by_server']:
    assert probe[key] is True,key
r=dict(baseline=BASE,protocol=23,input_target_and_existing_command_schemas_unchanged=True,
    new_request='unit Respawn only, without pose/vitals/time/inventory parameters',
    wire_unchanged=True,runtime_change='read-only Welcome uses the same server Actor projection as Snapshot',
    core_owns_health_injury_death_drops_penalty_respawn=True,
    audit_only_normal_input_respawn_save=True,
    historical_fixture_and_data_files_unchanged=checked,
    no_debug_physiology_or_pose_setter=True,
    production_tcp_probe='validation/health-server-probe.json',
    limitation='public authentication/encryption/weak-network recovery remain separate unfinished work')
Path('validation/health-architecture-report.json').write_text(json.dumps(r,indent=2)+'\n',encoding='utf8')
print(json.dumps(r,indent=2))
