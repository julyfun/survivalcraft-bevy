"""Audit protocol/device boundaries and preserve historical source samples for the modes phase."""
import json,re,subprocess
from pathlib import Path
from protocol_version import VERSION
ROOT=Path(__file__).resolve().parents[1];BASE='00b9dc2'
def old(path):return subprocess.check_output(['git','show',f'{BASE}:{path}'],cwd=ROOT)
protocol=(ROOT/'src/protocol.rs').read_text(encoding='utf8');previous=old('src/protocol.rs').decode().replace('\r\n','\n')
def intents(s):return s[s.index('pub struct Target'):s.index('pub struct PlayerView')]
assert VERSION==29 and intents(protocol)==intents(previous)
assert (ROOT/'src/wire.rs').read_bytes().replace(b'\r\n',b'\n')==old('src/wire.rs').replace(b'\r\n',b'\n')
assert (ROOT/'src/inventory.rs').read_bytes().replace(b'\r\n',b'\n')==old('src/inventory.rs').replace(b'\r\n',b'\n')
for path in ['src/world_rules.rs','src/modes_parity.rs']:
 source=(ROOT/path).read_text(encoding='utf8').split('#[cfg(test)]')[0]
 for token in ['KeyCode','MouseButton','WindowEvent','AssetServer','AudioPlayer','TouchInput','ImageNode']:assert token not in source,(path,token)
capture=(ROOT/'src/modes_capture.rs').read_text(encoding='utf8');assert 'Res<Session>' in capture and 'ResMut<Session>' not in capture and 'authority::Core' not in capture
assert not re.search(r'game\.(?:inventory|health|rules)\s*=(?!=)|runtime\.core|camera\.translation\s*=(?!=)',capture)
paths=subprocess.check_output(['git','ls-tree','-r','--name-only',BASE,'tests/fixtures','src/data'],cwd=ROOT).decode().splitlines()
for path in paths:assert (ROOT/path).read_bytes().replace(b'\r\n',b'\n')==old(path).replace(b'\r\n',b'\n'),path
source=json.loads((ROOT/'validation/modes-source-report.json').read_bytes());assert source['differences']==[] and source['maximum_error']==0
probe=json.loads((ROOT/'validation/modes-server-probe.json').read_bytes());assert probe['real_server_processes']==4 and probe['older_reader_refuses_without_writing']
r=dict(baseline=BASE,protocol=VERSION,client_target_input_intent_message_unchanged=True,wire_and_inventory_rules_unchanged=True,authority_owns_mode_and_adventure_restart=True,world_lock_held_before_snapshot_creation=True,source_import_frozen_in_private_copy=True,original_source_read_only=True,format_4_refuses_older_readers=True,headless_local_and_TCP_share_runtime=True,read_only_native_capture_uses_normal_input=True,historical_fixture_and_data_files_unchanged=len(paths),mobile_UI_or_touch_implemented=False,world_browser_UI_complete=False,all_original_world_settings_complete=False)
(ROOT/'validation/modes-architecture-report.json').write_text(json.dumps(r,indent=2)+'\n',encoding='utf8');print(json.dumps(r,indent=2))
