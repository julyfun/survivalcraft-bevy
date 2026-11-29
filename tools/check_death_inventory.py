"""Verify source execution, authority evidence and untouched historical data/save."""
import gzip
import hashlib
import json
from pathlib import Path
import subprocess
ROOT=Path(__file__).resolve().parents[1]
BASE='241d3be'
rows=subprocess.check_output(['git','ls-tree','-r','--format=%(objectname) %(path)',BASE],cwd=ROOT).splitlines()
old=[row.split(b' ',1) for row in rows if row.split(b' ',1)[1].startswith((b'tests/fixtures/',b'src/data/'))]
assert len(old)==1031,len(old)
stream=subprocess.check_output(['git','cat-file','--batch'],input=b'\n'.join(sha for sha,_ in old)+b'\n',cwd=ROOT)
position=0
for sha,name in old:
    end=stream.index(b'\n',position);header=stream[position:end].split();assert header[0]==sha and header[1]==b'blob'
    start=end+1;size=int(header[2]);assert (ROOT/name.decode()).read_bytes()==stream[start:start+size],name
    position=start+size+1
for name in ['Cargo.toml','Cargo.lock','.cargo/config.toml']:
    assert subprocess.check_output(['git','show',f'{BASE}:{name}'],cwd=ROOT).replace(b'\r\n',b'\n')==(ROOT/name).read_bytes().replace(b'\r\n',b'\n')
folder=ROOT/'tests/fixtures/death-inventory24';raw=gzip.decompress((folder/'reference.json.gz').read_bytes());manifest=json.loads((folder/'manifest.json').read_bytes())
assert hashlib.sha256(raw).hexdigest()==manifest['sha256'] and manifest['cases']==24 and manifest['drops']==180
for name in ['reference.json','reference.json.gz','manifest.json']:
    assert (ROOT/'target/death-inventory-reference'/name).read_bytes()==(ROOT/'target/death-inventory-reference-repeat'/name).read_bytes(),name
assert raw==(ROOT/'target/death-inventory-reference/reference.json').read_bytes()
assert (folder/'order.json').read_bytes()==(ROOT/'target/death-inventory-order/reference.json').read_bytes()==(ROOT/'target/death-inventory-order-repeat/reference.json').read_bytes()
source=json.loads((ROOT/'validation/death-inventory-source-report.json').read_bytes());assert source['cases']==24 and source['drops']==180 and source['maximum_velocity_error']==0 and source['slot_or_rng_differences']==0
authority=json.loads((ROOT/'validation/death-inventory-authority-report.json').read_bytes());assert len(authority)==12 and all(c['actual_world_property_switches'] and not c['post_runtime_state_injection'] for c in authority)
rea=json.loads((ROOT/'validation/death-inventory-rea-evidence.json').read_bytes());assert len(rea['methods'])==297 and all(not m['truncated'] and m['status']=='present' for m in rea['methods'])
server=json.loads((ROOT/'validation/death-inventory-server.json').read_bytes())
assert server['corrected_processes']==4 and server['old_reader_processes']==2 and server['baseline_reproduction_processes']==1
assert server['actual_baseline_missing_normal_stacks']==3 and server['actual_baseline_discards_hidden_normal_on_respawn'] and server['no_post_runtime_state_injection']
assert server['baseline_binary_sha256']=='194bceaa35bba0284985b40d2219794a6409e790110f62a8f25d37478b08e5c4'
assert '188 passed; 0 failed; 0 ignored' in (ROOT/'target/death-inventory-full-tests.log').read_text(encoding='utf8')
assert 'Finished' in (ROOT/'target/death-inventory-clippy.log').read_text(encoding='utf8')
protected=Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json';protected_sha=hashlib.sha256(protected.read_bytes()).hexdigest()
assert protected_sha=='799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
report=dict(format='DEATH-INVENTORY-AUDIT/1',baseline=BASE,protocol=34,max_supported_save_format=7,historical_fixtures_and_data_unchanged=len(old),
            source_cases=24,source_drops=180,source_differences=0,complete_rea_methods=297,mode_transport_cases=12,full_tests=188,ignored=0,
            strict_clippy=True,corrected_dedicated_processes=4,compatible_old_readers=2,actual_baseline_reproduction=True,
            protected_save_sha256=protected_sha,binary_sha256=server['binary_sha256'],baseline_binary_sha256=server['baseline_binary_sha256'])
(ROOT/'validation/death-inventory-audit.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
