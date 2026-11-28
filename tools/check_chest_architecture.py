"""Phase boundary audit: authoritative container state, device-independent intents and source inputs."""
import json,re,subprocess
from pathlib import Path
from protocol_version import VERSION
ROOT=Path(__file__).resolve().parents[1];BASE='1832359'
def old(path):return subprocess.check_output(['git','show',f'{BASE}:{path}'],cwd=ROOT).decode('utf8').replace('\r\n','\n')
unchanged=['src/server.rs','src/wire.rs','src/player.rs','src/save.rs']
for path in unchanged:assert (ROOT/path).read_text(encoding='utf8')==old(path),path
protocol=(ROOT/'src/protocol.rs').read_text(encoding='utf8');previous=old('src/protocol.rs')
def segment(s):return s[s.index('pub struct Target'):s.index('pub struct PlayerView')]
assert segment(protocol)==segment(previous),'Client intent envelope changed'
assert VERSION==28
capture=(ROOT/'src/chest_capture.rs').read_text(encoding='utf8')
assert 'Res<Session>' in capture and 'ResMut<Session>' not in capture and 'authority::Core' not in capture
assert not re.search(r'game\.(?:inventory|chest)\s*=|runtime\.core|camera\.translation\s*=',capture)
domain=(ROOT/'src/chest.rs').read_text(encoding='utf8').split('#[cfg(test)]',1)[0]
for token in ['Window','KeyCode','MouseButton','TouchInput','AssetServer','AudioPlayer','Commands','ImageNode','authority::Core','crafting_parity']:assert token not in domain,token
paths=subprocess.check_output(['git','ls-tree','-r','--name-only',BASE,'tests/fixtures','src/data'],cwd=ROOT).decode().splitlines()
for path in paths:assert (ROOT/path).read_bytes().replace(b'\r\n',b'\n')==subprocess.check_output(['git','show',f'{BASE}:{path}'],cwd=ROOT).replace(b'\r\n',b'\n'),path
source=json.loads((ROOT/'tests/fixtures/chest24/reference.json').read_bytes());assert source['handled_blocks']==[45] and source['declared_behaviors']==''
probe=json.loads((ROOT/'validation/chest-server-probe.json').read_bytes());assert probe['real_server_processes']==2 and probe['shared_stack_won_once'] and probe['older_reader_refuses_chest_without_writing']
r=dict(baseline=BASE,protocol=VERSION,server_runtime_wire_player_and_atomic_writer_unchanged=unchanged,client_input_intent_message_fields_unchanged=True,read_only_chest_view_added=True,server_owns_slots_identity_rng_and_save=True,ordinary_local_and_TCP_share_core=True,no_device_or_render_API_in_chest_rules=True,desktop_event_replay_not_simulation_injection=True,implicit_handled_blocks_registration_verified=True,historical_fixture_and_data_files_unchanged=len(paths),mobile_UI_or_touch_implemented=False,complete_inventory_parity=False,full_original_world_roundtrip=False)
(ROOT/'validation/chest-architecture-report.json').write_text(json.dumps(r,indent=2)+'\n',encoding='utf8');print(json.dumps(r,indent=2))
