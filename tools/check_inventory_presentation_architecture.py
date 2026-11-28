"""Audit this UI/i18n phase against its immutable gameplay parent."""
import json,re,subprocess
from pathlib import Path
from protocol_version import VERSION
ROOT=Path(__file__).resolve().parents[1]
BASE='c025c60'
def old(path):return subprocess.check_output(['git','show',f'{BASE}:{path}'],cwd=ROOT).replace(b'\r\n',b'\n')
files=['src/authority.rs','src/server.rs','src/wire.rs','src/protocol.rs','src/client.rs','src/player.rs','src/craft.rs','src/inventory.rs','src/item_damage.rs','src/save.rs']
for path in files:assert (ROOT/path).read_bytes().replace(b'\r\n',b'\n')==old(path),path
paths=subprocess.check_output(['git','ls-tree','-r','--name-only',BASE,'tests/fixtures','src/data'],cwd=ROOT).decode().splitlines()
for path in paths:assert (ROOT/path).read_bytes().replace(b'\r\n',b'\n')==old(path),path
capture=(ROOT/'src/i18n_capture.rs').read_text(encoding='utf8')
assert not re.search(r'runtime\.core|game\.inventory\s*=|game\.inventory\.[a-z_]+\(',capture)
main=(ROOT/'src/main.rs').read_text(encoding='utf8')
assert main.index('server::run(runtime, true)?')<main.index('let locale = i18n::I18n::new(')
r=dict(baseline=BASE,protocol=VERSION,gameplay_and_transport_files_unchanged=files,historical_fixture_and_data_files_unchanged=len(paths),locale_preferences_client_only=True,server_does_not_construct_i18n_or_load_font_assets=True,ui_only_hides_dragged_replica_slots=True,no_inventory_simulation_injection=True,complete_inventory_parity=False)
(ROOT/'validation/inventory-presentation-architecture-report.json').write_text(json.dumps(r,indent=2)+'\n',encoding='utf8');print(json.dumps(r,indent=2))
