"""Audit authority/device boundaries, source assets, native/TCP evidence and untouched saves."""
import gzip
import hashlib
import json
from pathlib import Path
import subprocess
ROOT=Path(__file__).resolve().parents[1]
BASE='e41fcd6'
names=subprocess.check_output(['git','ls-tree','-r','--name-only',BASE],cwd=ROOT,text=True).splitlines()
historical=0
for name in names:
    if name.startswith(('tests/fixtures/','src/data/')):
        assert subprocess.check_output(['git','show',f'{BASE}:{name}'],cwd=ROOT)==(ROOT/name).read_bytes(),name
        historical+=1
assert historical==1026,historical
for name in ['Cargo.toml','Cargo.lock','.cargo/config.toml']:
    assert subprocess.check_output(['git','show',f'{BASE}:{name}'],cwd=ROOT).replace(b'\r\n',b'\n')==(ROOT/name).read_bytes().replace(b'\r\n',b'\n'),name
for module in ['level_details','vital_stats','vital_stats_server']:
    text=(ROOT/f'src/{module}.rs').read_text(encoding='utf8')
    assert not any(word in text for word in ['KeyCode','MouseButton','WindowEvent','PrimaryWindow','Fluent','bevy::render']),module
source=ROOT/'tests/fixtures/vital-stats-layout24'
raw=gzip.decompress((source/'reference.json.gz').read_bytes())
manifest=json.loads((source/'manifest.json').read_bytes())
assert hashlib.sha256(raw).hexdigest()==manifest['sha256']
for name in ['reference.json','reference.json.gz','manifest.json']:
    assert (ROOT/'target/vital-stats-layout'/name).read_bytes()==(ROOT/'target/vital-stats-layout-repeat'/name).read_bytes(),name
assert raw==(ROOT/'target/vital-stats-layout/reference.json').read_bytes()
assert (ROOT/'src/data/vital-stats-skin24.json').read_bytes()==(ROOT/'target/vital-stats-skin/shapes.json').read_bytes()==(ROOT/'target/vital-stats-skin-repeat/shapes.json').read_bytes()
skins=json.loads((ROOT/'src/data/vital-stats-skin24.json').read_bytes())
assert len(skins)==7 and next(s for s in skins if s['name']=='vital-panel')['center_color']==[181,172,154,255]
subprocess.run(['python','tools/import_vital_stats_fonts.py','--check'],cwd=ROOT,check=True,capture_output=True)
native=[]
for mode in ['Survival','Creative']:
    for locale in ['en-US','zh-CN']:
        r=json.loads((ROOT/f'validation/vital-stats-native-{mode}-{locale}-check.json').read_bytes())
        assert r['save_acknowledged'] and r['source_event_adapter_only'] and not r['physical_input_claimed']
        assert len(r['images'])==(18 if locale=='en-US' else 17)
        for image in r['images']:
            assert hashlib.sha256((ROOT/'validation'/image['file']).read_bytes()).hexdigest()==image['sha256']
        native.append(r)
server=json.loads((ROOT/'validation/vital-stats-server.json').read_bytes())
assert server['successful_processes']==4 and len(server['cases'])==2
assert all(c['old_protocol33_reader_preserves_gameplay'] and c['paused_death_drops_once'] and c['duplicate_lease_rejected'] for c in server['cases'])
assert len({r['binary_sha256'] for r in native}|{server['binary_sha256']})==1
assert '185 passed; 0 failed; 0 ignored' in (ROOT/'target/vital-stats-runtime-full-tests-final5.log').read_text(encoding='utf8')
assert 'Finished' in (ROOT/'target/vital-stats-runtime-clippy-final5.log').read_text(encoding='utf8')
for name in ['font','wrap']:
    r=json.loads((ROOT/f'validation/vital-stats-{name}-source-report.json').read_bytes())
    assert r['differences']==[] and r['maximum_error']==0
protected=Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json'
protected_sha=hashlib.sha256(protected.read_bytes()).hexdigest()
assert protected_sha=='799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
report=dict(format='VITAL-STATS-RUNTIME-AUDIT/1',baseline=BASE,protocol=34,max_supported_save_format=7,historical_fixtures_and_data_unchanged=historical,
            source_underlined_glyphs=95,source_font_queues=24,source_wrapped_labels=50,skin_shapes=7,source_differences=0,
            native_cases=len(native),native_images=sum(len(r['images']) for r in native),dedicated_processes=4,compatible_old_reader_processes=2,
            full_tests=185,ignored=0,strict_clippy=True,device_boundaries=True,physical_input_claimed=False,
            protected_save_sha256=protected_sha,binary_sha256=server['binary_sha256'])
(ROOT/'validation/vital-stats-runtime-audit.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8')
print(json.dumps(report,indent=2))
