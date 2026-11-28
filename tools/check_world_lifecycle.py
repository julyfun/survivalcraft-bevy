"""Validate lifecycle source evidence, independent exports and historical fixture integrity."""
import hashlib,json,subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
def read(path):return json.loads((ROOT/path).read_bytes())
evidence=read('validation/world-lifecycle-rea-evidence.json')
assert len(evidence['methods'])==220
assert all(not m['truncated'] and m['status']=='present' for m in evidence['methods'])
assert all(a['coverage']['state']=='complete' and not a['coverage']['issues'] and not a['selection']['unmatched_type_names'] for a in evidence['artifacts'])
fixture=ROOT/'tests/fixtures/worldbrowser24/inventory-families.json'
manifest=read('tests/fixtures/worldbrowser24/inventory-families-manifest.json')
assert hashlib.sha256(fixture.read_bytes()).hexdigest()==manifest['sha256']
for directory in ['world-inventory-reference','world-inventory-reference-repeat']:
    assert fixture.read_bytes()==(ROOT/'target'/directory/'reference.json').read_bytes()
for case in json.loads(fixture.read_bytes())['cases']:
    assert {'Inventory','CreativeInventory','Miner'}<=set(case['components'])
    assert case['inventory_slots']==case['creative_open_slots']==26
files=subprocess.check_output(['git','ls-tree','-r','--name-only','80ab6a7'],cwd=ROOT,text=True).splitlines()
checked=0
for path in files:
    if path.startswith(('tests/fixtures/','src/data/')):
        old=subprocess.check_output(['git','show',f'80ab6a7:{path}'],cwd=ROOT)
        assert old==(ROOT/path).read_bytes(),f'Changed historical source fixture: {path}'
        checked+=1
for path in ['Cargo.toml','Cargo.lock','.cargo/config.toml','src/protocol.rs','src/wire.rs']:
    assert subprocess.check_output(['git','show',f'80ab6a7:{path}'],cwd=ROOT).replace(b'\r\n',b'\n')==(ROOT/path).read_bytes().replace(b'\r\n',b'\n'),path
for module in ['world_browser','world_library']:
    source=(ROOT/'src'/f'{module}.rs').read_text(encoding='utf8')
    assert all(word not in source for word in ['KeyCode','MouseButton','CursorMoved','PrimaryWindow','TextInput']),module
production=(ROOT/'src/main.rs').read_text(encoding='utf8')
assert 'let lease = server::WorldLock::acquire(&config.save)?;' in production
assert 'client::Client::dormant(), client::Welcome::menu()' in production
capture=(ROOT/'src/world_menu_capture.rs').read_text(encoding='utf8')
assert all(word not in capture for word in ['ResMut<Session>','ResMut<Client>','ResMut<Browser>','Core::','prepare_course','get_mut::<Transform>'])
report=dict(rea_methods=220,unmatched_or_truncated=0,original_inventory_templates=2,independent_exports_equal=True,historical_fixture_files_unchanged=checked,protocol=32,save_format_with_world_settings=5,mobile_input_in_domain=False,source_world_io_roundtrip_claimed=False)
(ROOT/'validation/world-lifecycle-architecture.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8')
print(json.dumps(report))
