"""Verify the bounded replacement fix without altering historical gameplay evidence."""
import hashlib,json,subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
BASE='b2bad4b'
rows=[row.split(b' ',1) for row in subprocess.check_output(['git','ls-tree','-r','--format=%(objectname) %(path)',BASE],cwd=ROOT).splitlines()]
frozen=[r for r in rows if r[1].startswith((b'tests/fixtures/',b'src/data/',b'validation/'))]
hashes=subprocess.check_output(['git','hash-object','--stdin-paths'],input=b'\n'.join(n for _,n in frozen)+b'\n',cwd=ROOT).splitlines()
assert len(hashes)==len(frozen)
for (expected,name),actual in zip(frozen,hashes):assert expected==actual,name
changed=subprocess.check_output(['git','diff',BASE,'--name-only','--','src','Cargo.toml','Cargo.lock','.cargo'],cwd=ROOT).decode().splitlines()
assert set(changed)<=set(['src/save.rs','src/save_tests.rs']),changed
transient=json.loads((ROOT/'validation/atomic-save-transient-report.json').read_bytes());assert len(transient)==2
assert all(c['old_one_shot_os_error'] in [5,32,33] and c['replacement_complete'] and c['serializer_calls']==(0 if c['bytes_api'] else 1) for c in transient)
permanent=json.loads((ROOT/'validation/atomic-save-permanent-report.json').read_bytes())
assert 500<=permanent['bounded_failure_ms']<4000 and all(permanent[k] for k in ['old_bytes_preserved','temp_cleaned','retry_after_release_succeeds','directory_failure_is_immediate'])
server=json.loads((ROOT/'validation/atomic-save-server-report.json').read_bytes())
assert server['current_processes']==4 and server['baseline_processes']==1 and server['prior_reader_processes']==1 and server['no_post_runtime_state_injection']
assert server['baseline']['expected_failure'] and server['baseline']['exit_code']!=0 and 'os error 5' in server['baseline']['observed_error']
assert [c['expected_failure'] for c in server['cases']]==[False,False,True,True]
assert all(c['two_tcp_clients'] and c['old_bytes_unchanged_while_locked'] and c['inventory_preserved'] for c in server['cases'])
assert server['cases'][-1]['readonly_attribute_preserved'] and 'after 1 attempt(s)' in server['cases'][-1]['observed_error']
assert '193 passed; 0 failed; 0 ignored' in (ROOT/'target/atomic-save-full-tests.log').read_text(encoding='utf8')
assert 'Finished' in (ROOT/'target/atomic-save-clippy.log').read_text(encoding='utf8')
protected=Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json';sha=hashlib.sha256(protected.read_bytes()).hexdigest()
assert sha=='799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
report=dict(baseline=BASE,protocol=34,maximum_save_format=7,windows_retry_window_ms=500,retry_step_ms=20,
            historical_files_unchanged=len(frozen),gameplay_transport_schema_and_dependencies_unchanged=True,
            actual_os_handle_unit_cases=2,permanent_and_serialization_integrity_pass=True,full_tests=193,ignored=0,strict_clippy=True,
            current_dedicated_processes=4,baseline_processes=1,prior_reader_processes=1,private_worlds_only=True,
            binary_sha256=server['binary_sha256'],protected_save_sha256=sha,original_transient_failure_process_identity_proven=False)
(ROOT/'validation/atomic-save-audit.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps(report,indent=2))
