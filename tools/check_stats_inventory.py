"""Audit original slot traces, ordinary UI/authority paths and unchanged historical evidence."""
import gzip
import hashlib
import json
from pathlib import Path
import subprocess

ROOT=Path(__file__).resolve().parents[1]
BASE='247b4b0'
rows=[row.split(b' ',1) for row in subprocess.check_output(['git','ls-tree','-r','--format=%(objectname) %(path)',BASE],cwd=ROOT).splitlines()]
frozen=[row for row in rows if row[1].startswith((b'tests/fixtures/',b'src/data/',b'validation/'))]
hashes=subprocess.check_output(['git','hash-object','--stdin-paths'],input=b'\n'.join(name for _,name in frozen)+b'\n',cwd=ROOT).splitlines()
assert len(hashes)==len(frozen)
for (expected,name),actual in zip(frozen,hashes):assert expected==actual,name
changed=subprocess.check_output(['git','diff',BASE,'--name-only','--','src','Cargo.toml','Cargo.lock','.cargo'],cwd=ROOT).decode().splitlines()
assert set(changed)<=set(['src/craft.rs','src/inventory_ui.rs','src/vital_stats_ui.rs','src/main.rs','src/stats_inventory_capture.rs','src/stats_inventory_course.rs','src/stats_inventory_tests.rs']),changed
capture=(ROOT/'src/stats_inventory_capture.rs').read_text(encoding='utf8')
assert 'ResMut<Session>' not in capture and 'ResMut<Core>' not in capture and 'game.inventory =' not in capture
fixture=ROOT/'tests/fixtures/stats-inventory24';raw=gzip.decompress((fixture/'reference.json.gz').read_bytes());manifest=json.loads((fixture/'manifest.json').read_bytes())
assert hashlib.sha256(raw).hexdigest()==manifest['sha256'] and manifest['traces']==2 and manifest['frames']==30
first,repeat=ROOT/'target/stats-inventory-reference',ROOT/'target/stats-inventory-reference-repeat'
for name in ['reference.json','reference.json.gz','manifest.json']:assert (first/name).read_bytes()==(repeat/name).read_bytes(),name
assert raw==(first/'reference.json').read_bytes()
rea=json.loads((ROOT/'validation/stats-inventory-rea-evidence.json').read_bytes());assert len(rea['methods'])==432 and all(m['status']=='present' and not m['truncated'] for m in rea['methods'])
window=json.loads((ROOT/'validation/stats-inventory-window-event-report.json').read_bytes())
assert len(window)==8 and all(c['source_frames']==15 and c['actual_receive_send_server_app'] and c['hidden_crafting_unchanged'] and c['no_post_runtime_inventory_or_core_writes'] for c in window)
native=[]
for mode,locale,dpi in [('Survival','en-US',1),('Creative','en-US',1),('Survival','zh-CN',2),('Creative','zh-CN',2)]:
    report=json.loads((ROOT/f'validation/stats-inventory-native-{mode}-{locale}-dpi{dpi}-check.json').read_bytes())
    assert report['source_differences']==0 and report['source_frames']==15 and len(report['images'])==22 and report['save_acknowledged'] and report['hidden_crafting_unchanged']
    assert not report['post_runtime_core_inventory_or_camera_writes'] and not report['physical_input_claimed']
    for image in report['images']:assert hashlib.sha256((ROOT/'validation'/image['file']).read_bytes()).hexdigest()==image['sha256']
    native.append(report)
assert len({r['binary_sha256'] for r in native})==1
assert '190 passed; 0 failed; 0 ignored' in (ROOT/'target/stats-inventory-full-tests-final2.log').read_text(encoding='utf8')
assert 'Finished' in (ROOT/'target/stats-inventory-clippy-final.log').read_text(encoding='utf8')
assert (ROOT/'target/stats-inventory-lock-repeat.log').read_text(encoding='utf8').count('1 passed; 0 failed')==12
protected=Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json';protected_sha=hashlib.sha256(protected.read_bytes()).hexdigest()
assert protected_sha=='799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
result=dict(baseline=BASE,protocol=34,maximum_save_format=7,historical_files_unchanged=len(frozen),
            authority_and_transport_unchanged=True,source_traces=2,source_frames=30,complete_rea_methods=432,
            actual_window_local_tcp_dpi_cases=8,source_state_comparisons=120,native_processes=4,native_images=88,
            source_differences=0,full_tests=190,ignored=0,strict_clippy=True,isolated_exit_save_rechecks=12,
            physical_input_claimed=False,original_framebuffer_compared=False,
            binary_sha256=native[0]['binary_sha256'],protected_save_sha256=protected_sha)
(ROOT/'validation/stats-inventory-audit.json').write_text(json.dumps(result,indent=2)+'\n',encoding='utf8');print(json.dumps(result,indent=2))
