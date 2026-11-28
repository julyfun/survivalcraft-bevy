"""Source provenance, repeated inventory execution and domain boundary checks."""
import hashlib,json,subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
def read(path):return json.loads((ROOT/path).read_bytes())
folder=ROOT/'tests/fixtures/inventorymodes24';reference=folder/'reference.json';manifest=read('tests/fixtures/inventorymodes24/manifest.json')
assert hashlib.sha256(reference.read_bytes()).hexdigest()==manifest['sha256']
for directory in ['inventory-modes-reference','inventory-modes-repeat']:
 assert reference.read_bytes()==(ROOT/'target'/directory/'reference.json').read_bytes()
source=json.loads(reference.read_bytes());assert len(source['cases'])==12 and len(source['npc'])==6
for case in source['cases']:
 assert case['active']==case['creative' if case['mode']==0 else 'normal']
 assert case['normal']['slots'][0]['count']==12 and case['creative']['slots'][0]['count']==9999
assert all(case['active_type']=='Game.ComponentInventory' for case in source['npc'])
rea=read('validation/world-properties-rea-evidence.json');assert len(rea['methods'])==208
assert all(m['status']=='present' and not m['truncated'] for m in rea['methods'])
assert all(a['coverage']['state']=='complete' and not a['coverage']['issues'] and not a['selection']['unmatched_type_names'] for a in rea['artifacts'])
paths=subprocess.check_output(['git','ls-tree','-r','--name-only','52214b4'],cwd=ROOT,text=True).splitlines();count=0
for path in paths:
 if path.startswith(('tests/fixtures/','src/data/')):
  assert subprocess.check_output(['git','show',f'52214b4:{path}'],cwd=ROOT)==(ROOT/path).read_bytes(),path
  count+=1
for path in ['Cargo.toml','Cargo.lock','.cargo/config.toml','src/protocol.rs','src/wire.rs']:
 assert subprocess.check_output(['git','show',f'52214b4:{path}'],cwd=ROOT).replace(b'\r\n',b'\n')==(ROOT/path).read_bytes().replace(b'\r\n',b'\n'),path
for name in ['world_edit','inventory_modes','world_library']:
 body=(ROOT/'src'/f'{name}.rs').read_text(encoding='utf8');assert all(word not in body for word in ['KeyCode','MouseButton','PrimaryWindow','EditableText','Localized']),name
capture=(ROOT/'src/world_menu_capture.rs').read_text(encoding='utf8');assert all(word not in capture for word in ['ResMut<Session>','ResMut<Client>','ResMut<Browser>','Core::','prepare_course'])
report=dict(format='WORLD-PROPERTIES/1',protocol=32,dual_inventory_save_format=6,original_paired_roundtrips=12,original_npc_selections=6,independent_repeat_equal=True,rea_methods=208,historical_source_fixture_files_unchanged=count,source_world_filesystem_execution_claimed=False,domain_has_device_ui_or_locale_dependencies=False)
(ROOT/'validation/world-properties-architecture.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report))
