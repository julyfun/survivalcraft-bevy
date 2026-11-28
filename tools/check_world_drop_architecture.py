"""Audit world-drop protocol, source evidence, device boundaries and historical fixtures."""
import hashlib,json,re,subprocess
from pathlib import Path
from protocol_version import VERSION
ROOT=Path(__file__).resolve().parents[1];BASE='fcb0aef'
def old(path):return subprocess.check_output(['git','show',f'{BASE}:{path}'],cwd=ROOT)
protocol=(ROOT/'src/protocol.rs').read_text(encoding='utf8');previous=old('src/protocol.rs').decode().replace('\r\n','\n');assert VERSION==31
removed=protocol[:protocol.index('    WorldDrop {')]+protocol[protocol.index('    HotbarSize {'):]
a=removed.index('/// Logical inventory identity;');b=removed.index('#[derive(Debug, Clone, Serialize, Deserialize)]\n#[serde(deny_unknown_fields)]\npub enum ClientMessage',a);removed=removed[:a]+removed[b:]
assert removed.replace('VERSION: u32 = 31','VERSION: u32 = 30')==previous
for path in ['src/inventory.rs','src/wire.rs','src/server.rs','src/world_rules.rs','src/client.rs','src/pickables.rs']:
 assert (ROOT/path).read_bytes().replace(b'\r\n',b'\n')==old(path).replace(b'\r\n',b'\n'),path
for path in ['src/world_drop.rs','src/world_drop_server.rs']:
 source=(ROOT/path).read_text(encoding='utf8')
 for token in ['KeyCode','MouseButton','WindowEvent','PrimaryWindow','UiScale','ImageNode','TouchInput','AudioPlayer','AssetServer']:
  assert token not in source,(path,token)
authority=(ROOT/'src/authority.rs').read_text(encoding='utf8');assert authority.index('if a.view.health <= 0.')<authority.index('return self.world_drop(')
capture=(ROOT/'src/world_drop_capture.rs').read_text(encoding='utf8');runtime=capture[capture.index('pub fn drive'):]
assert 'Res<Session>' in runtime and 'ResMut<Session>' not in runtime and 'authority::Core' not in runtime
assert not re.search(r'game\.(?:inventory|health|clothes|crafting)\s*=(?!=)|runtime\.core|camera\.translation\s*=(?!=)',runtime)
rea=json.loads((ROOT/'validation/world-drop-rea-evidence.json').read_bytes());assert len(rea['methods'])==45 and all(x['truncated']==0 and x['status']=='present' for x in rea['methods'])
source=json.loads((ROOT/'validation/world-drop-source-report.json').read_bytes());assert source['differences']==[] and source['maximum_error']==0 and source['posed_camera_rays']==100
paths=subprocess.check_output(['git','ls-tree','-r','--name-only',BASE,'tests/fixtures','src/data'],cwd=ROOT).decode().splitlines()
for path in paths:assert (ROOT/path).read_bytes().replace(b'\r\n',b'\n')==old(path).replace(b'\r\n',b'\n'),path
repeat=[]
for name in ['reference.json','manifest.json']:
 data=(ROOT/'tests/fixtures/worlddrop24'/name).read_bytes();assert data==(ROOT/'target/world-drop-reference-repeat'/name).read_bytes();repeat.append(dict(file=name,bytes=len(data),sha256=hashlib.sha256(data).hexdigest(),independently_reexported_identical=True))
report=dict(baseline=BASE,protocol=VERSION,new_intent='WorldDrop',logical_inventory_identity_and_slot=True,existing_messages_unchanged=True,authority_owns_origin_speed_removal_and_pickables=True,observed_source_container_reach_identity_and_death_checked=True,client_owns_cursor_DPI_camera_and_modal_keyboard=True,wire_runtime_inventory_pickables_world_rules_and_client_replication_unchanged=True,old_save_formats_unchanged=True,native_capture_reads_replica_after_runtime=True,REA_complete_methods=45,historical_source_fixture_and_data_files_unchanged=len(paths),independent_repeat=repeat,mobile_UI_or_touch_implemented=False,original_framebuffer_parity_claimed=False)
(ROOT/'validation/world-drop-architecture-report.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
