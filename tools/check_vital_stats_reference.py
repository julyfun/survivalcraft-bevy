"""Freeze executed vital-stats evidence before its production UI integration."""
import gzip
import hashlib
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
BASE = 'cc9c30a'
folder = ROOT/'tests/fixtures/vital-stats24'
raw = gzip.decompress((folder/'reference.json.gz').read_bytes())
source = json.loads(raw)
manifest = json.loads((folder/'manifest.json').read_bytes())
assert hashlib.sha256(raw).hexdigest() == manifest['sha256']
assert {k: len(source[k]) for k in ['cases','garments','chokes','draws','topics','dialogs']} == {
    'cases':720,'garments':41,'chokes':72,'draws':413,'topics':8,'dialogs':24}
assert not source['help_constructor_executed']
blocked = json.loads((ROOT/'validation/vital-stats-help-constructor.json').read_bytes())
assert not blocked['constructor_succeeded'] and blocked['exception']=='System.Reflection.ReflectionTypeLoadException'
assert any('Game.VersionsManager' in e['message'] for e in blocked['exception_chain'])
for name in ['vital-stats-reference','vital-stats-repeat']:
    for file in ['reference.json.gz','manifest.json']:
        assert (ROOT/'target'/name/file).read_bytes() == (folder/file).read_bytes()
    assert (ROOT/'target'/name/'reference.json').read_bytes() == raw
for mapping in ['assemblies','assets']:
    for name, expected in source[mapping].items():
        path = ROOT/'target/reference-runtime'/name
        if not path.exists():
            path = ROOT/'assets/imported'/name
        assert hashlib.sha256(path.read_bytes()).hexdigest() == expected, name
rea = json.loads((ROOT/'validation/vital-stats-rea-evidence.json').read_bytes())
assert len(rea['methods']) == 353 and all(not m['truncated'] and m['status']=='present' for m in rea['methods'])
assert all(a['coverage']['state']=='complete' and not a['coverage']['issues'] and not a['selection']['unmatched_type_names'] for a in rea['artifacts'])
count = 0
def original(name):
    return subprocess.check_output(['git','show',f'{BASE}:{name}'],cwd=ROOT)
def normalized(raw):
    return raw.replace(b'\r\n',b'\n')
for name in subprocess.check_output(['git','ls-tree','-r','--name-only',BASE],cwd=ROOT,text=True).splitlines():
    if name.startswith(('tests/fixtures/','src/data/')):
        assert original(name) == (ROOT/name).read_bytes(), name
        count += 1
assert count == 1023, count
for name in ['Cargo.toml','Cargo.lock','.cargo/config.toml','src/authority.rs','src/server.rs','src/client.rs','src/protocol.rs','src/wire.rs','src/health.rs','src/health_server.rs','src/vitals.rs','src/clothing_ui.rs']:
    assert normalized(original(name)) == normalized((ROOT/name).read_bytes()),name
main = normalized((ROOT/'src/main.rs').read_bytes())
for module in ['level_details','value_bar','vital_stats','vital_stats_parity']:
    main = main.replace(f'#[cfg(test)]\nmod {module};\n'.encode(),b'')
assert main == normalized(original('src/main.rs'))
for module in ['level_details','value_bar','vital_stats']:
    text = (ROOT/f'src/{module}.rs').read_text(encoding='utf8')
    assert all(token not in text for token in ['KeyCode','MouseButton','WindowEvent','Fluent','Localized','bevy::render'])
for name in ['widget','bar','choke']:
    assert json.loads((ROOT/f'validation/vital-stats-{name}-source-report.json').read_bytes())['differences'] == []
protected = Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json'
sha = hashlib.sha256(protected.read_bytes()).hexdigest()
assert sha == '799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
assert '180 passed; 0 failed; 0 ignored' in (ROOT/'target/vital-stats-full-tests.log').read_text(encoding='utf8')
assert 'Finished' in (ROOT/'target/vital-stats-clippy.log').read_text(encoding='utf8')
report = dict(format='VITAL-STATS-SOURCE-GATE/1',protocol=33,runtime_ui_integrated=False,
              full_tests_passed=180,asset_dependent_tests_not_skipped=True,strict_clippy_all_targets=True,
              widget_frames=720,clothing_lists=41,choke_updates=72,half_bar_draws=413,bar_vertices=33040,
              help_topics=8,actual_link_branches_and_dismissals=24,help_constructor_executed=False,
              help_normalization_basis='Static original CIL with explicit dictionary, then original GetTopic',
              independent_exports_byte_equal=True,rea_complete_methods=353,
              historical_fixture_and_data_files_unchanged=count,protected_save_sha256=sha,
              production_changed=False,original_full_scheduler_or_framebuffer_claimed=False)
(ROOT/'validation/vital-stats-source-architecture.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8')
print(json.dumps(report))
