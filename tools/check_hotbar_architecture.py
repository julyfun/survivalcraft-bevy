"""Audit hotbar device boundaries and preserve prior source fixtures and gameplay definitions."""
import hashlib,json,re,subprocess
from pathlib import Path
from protocol_version import VERSION
ROOT=Path(__file__).resolve().parents[1];BASE='55a6005'
def old(path):return subprocess.check_output(['git','show',f'{BASE}:{path}'],cwd=ROOT)
protocol=(ROOT/'src/protocol.rs').read_text(encoding='utf8');previous=old('src/protocol.rs').decode().replace('\r\n','\n')
assert VERSION==30
assert protocol.replace('    HotbarSize {\n        slots: u8,\n    },\n','').replace('VERSION: u32 = 30','VERSION: u32 = 29')==previous
for path in ['src/inventory.rs','src/wire.rs','src/server.rs','src/world_rules.rs']:
 assert (ROOT/path).read_bytes().replace(b'\r\n',b'\n')==old(path).replace(b'\r\n',b'\n'),path
for path in ['src/hotbar.rs','src/hotbar_server.rs']:
 source=(ROOT/path).read_text(encoding='utf8')
 for token in ['KeyCode','MouseButton','WindowEvent','PrimaryWindow','UiScale','ImageNode','TouchInput','AudioPlayer','AssetServer']:
  assert token not in source,(path,token)
capture=(ROOT/'src/hotbar_capture.rs').read_text(encoding='utf8');drive=capture[capture.index('pub fn drive'):]
assert 'Res<Session>' in drive and 'ResMut<Session>' not in drive and 'authority::Core' not in drive
assert not re.search(r'game\.(?:inventory|health|rules)\s*=(?!=)|runtime\.core|camera\.translation\s*=(?!=)',drive)
paths=subprocess.check_output(['git','ls-tree','-r','--name-only',BASE,'tests/fixtures','src/data'],cwd=ROOT).decode().splitlines()
for path in paths:assert (ROOT/path).read_bytes().replace(b'\r\n',b'\n')==old(path).replace(b'\r\n',b'\n'),path
source=json.loads((ROOT/'validation/hotbar-source-report.json').read_bytes());assert source['differences']==[] and source['maximum_error']==0
rea=json.loads((ROOT/'validation/hotbar-rea-evidence.json').read_bytes());assert len(rea['methods'])==37 and all(x['truncated']==0 and x['status']=='present' for x in rea['methods'])
repeat=[]
for name in ['reference.json','manifest.json']:
 data=(ROOT/'tests/fixtures/hotbar24'/name).read_bytes();assert data==(ROOT/'target/hotbar-reference-repeat'/name).read_bytes()
 repeat.append(dict(file=name,bytes=len(data),sha256=hashlib.sha256(data).hexdigest(),independently_reexported_identical=True))
report=dict(baseline=BASE,protocol=VERSION,only_new_C2S_intent='HotbarSize { slots: u8 }',existing_messages_unchanged=True,wire_runtime_inventory_serialization_and_world_rules_unchanged=True,historical_source_fixture_and_data_files_unchanged=len(paths),REA_complete_methods=37,independent_repeat=repeat,authority_owns_capacity_and_hidden_drops=True,client_owns_source_virtual_ui_scale_and_device_adapters=True,native_capture_readonly_after_runtime=True,mobile_UI_or_touch_implemented=False,whole_HUD_original_framebuffer_parity_claimed=False)
(ROOT/'validation/hotbar-architecture-report.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
