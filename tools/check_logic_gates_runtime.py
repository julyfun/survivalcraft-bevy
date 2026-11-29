"""Audit six-gate mechanisms and executable QA against the preceding frozen phase."""
import gzip
import hashlib
import json
from pathlib import Path
import subprocess

ROOT=Path(__file__).resolve().parents[1]
BASE='7cd6fb5'
def git(*args,**kwargs):return subprocess.check_output(['git',*args],cwd=ROOT,**kwargs)
def read(path):return json.loads((ROOT/path).read_bytes())
def sha(raw):return hashlib.sha256(raw).hexdigest()

rows=[r.split(b' ',1) for r in git('ls-tree','-r','--format=%(objectname) %(path)',BASE).splitlines()]
frozen=[(h,p) for h,p in rows if p.startswith((b'src/data/',b'tests/fixtures/',b'validation/'))]
actual=git('hash-object','--stdin-paths',input=b'\n'.join(p for _,p in frozen)+b'\n').splitlines()
assert len(actual)==len(frozen)
for (expected,path),current in zip(frozen,actual):assert expected==current,path
for path in ['Cargo.toml','Cargo.lock','.cargo/config.toml','src/server.rs','src/client.rs','src/protocol.rs']:
    assert git('diff',BASE,'--',path)==b'',path
protected=Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json'
assert sha(protected.read_bytes())=='799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
raw=gzip.decompress((ROOT/'tests/fixtures/logic-gates24/reference.json.gz').read_bytes())
manifest=read('tests/fixtures/logic-gates24/manifest.json')
assert sha(raw)==manifest['sha256']
source=json.loads(raw)
assert source['assemblies']['Survivalcraft.exe']=='74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
for directory in ['logic-gates-reference-complete-v2','logic-gates-reference-repeat-v2']:
    assert (ROOT/'target'/directory/'reference.json').read_bytes()==raw
    assert read(f'target/{directory}/manifest.json')==manifest
packed=(ROOT/'src/data/logic-gates-shapes24.json.gz').read_bytes()
pack=read('src/data/logic-gates-shapes24.json.manifest.json')
assert sha(packed)==pack['gzip_sha256'] and sha(gzip.decompress(packed))==pack['packed_sha256']
assert pack['source_sha256']==sha(raw) and not pack['simulation_traces_embedded']
rea=read('validation/logic-gates-rea-evidence.json')
assert len(rea['methods'])==274 and all(not m['truncated'] for m in rea['methods'])
assert all(a['coverage']['state']=='complete' and not a['selection']['unmatched_type_names'] for a in rea['artifacts'])
assert read('validation/logic-gates-source-rules.json')==dict(truth_queries=1662,placements=900,rotations=156,differences=0)
assert read('validation/logic-gates-source-networks.json')['float_bits_topology_queues_and_terrain_differences']==0
assert read('validation/logic-gates-source-geometry.json')['differences']==0
authority=read('validation/logic-gates-authority-report.json')
restart=read('validation/logic-gates-restart-report.json')
assert len(authority)==24 and len(restart)==4
assert {r['id'] for r in authority}=={140,137,143,156,134,135}
assert all(not r['post_runtime_state_injection'] and r['settled_evaluations']==0 and r['normal_four_rotations'] and r['normal_dig_and_replacement'] and r['normal_support_removal_drops_gate'] for r in authority)
assert all(r['actual_runtime_restart'] and r['saved_nondefault_rotation']==2 and r['post_restart_rotations_restore_signal'] and not r['post_runtime_state_injection'] for r in restart)
binary=ROOT/'target/dev/debug/survivalcraft-bevy-logic-gates-preview.exe';binary_sha=sha(binary.read_bytes())
assert sha((ROOT/'target/dev/debug/survivalcraft-bevy-electricity-preview.exe').read_bytes())=='25744d7962c76312e7331ab5492d68c9f4ed04d798846e944dbea55cccdc2198'
cli=read('validation/logic-gates-cli-rejections.json')
assert cli['binary_sha256']==binary_sha and len(cli['cases'])==5 and all(r['rejected'] for r in cli['cases'])
images=[]
for mode in ['Survival','Creative']:
    server=read(f'validation/logic-gates-server-{mode}.json')
    assert server['binary_sha256']==binary_sha and server['protocol']==36 and server['save_version']==7
    assert server['server_processes']==server['independent_tcp_clients']==2
    assert server['not_gate_inverts_authoritative_signal'] and server['post_restart_switch_off_on'] and server['no_click_replay']
    native=read(f'validation/logic-gates-native-{mode}.json')
    assert read(f'validation/logic-gates-native-{mode}-check.json')['binary_sha256']==binary_sha
    assert [s['intensity'] for s in native['states']]==[15,0,15]
    assert [s['point_lights'] for s in native['states']]==[1,0,1]
    assert all(s['render']['ready'] and s['tick']>s['snapshot_after_save'] for s in native['states'])
    assert all(s['inventory']==native['states'][0]['inventory'] for s in native['states'])
    assert not native['physical_input_claimed'] and not native['post_runtime_authority_or_camera_writes']
    for state in native['states']:
        path=ROOT/'validation'/state['image'];assert path.read_bytes().startswith(b'\x89PNG\r\n\x1a\n')
        images.append(dict(file=state['image'],sha256=sha(path.read_bytes())))
assert '228 passed; 0 failed; 0 ignored' in (ROOT/'target/logic-gates-final-tests.log').read_text(encoding='utf8')
clippy=(ROOT/'target/logic-gates-clippy.log').read_text(encoding='utf8');assert 'Finished' in clippy and 'error:' not in clippy
production=(ROOT/'src/logic_gates.rs').read_text(encoding='utf8').split('#[cfg(test)]')[0]
assert all(v not in production for v in ['KeyCode','MouseButton','WindowEvent','Fluent','AssetServer','std::fs','serde_json'])
report=dict(base=BASE,frozen_files=len(frozen),protected_save_unchanged=True,protocol=36,max_save_version=7,binary_sha256=binary_sha,
    gates=6,authority_cases=28,source_network_frames=720,native_states=6,independent_server_processes=4,tests=228,images=images,
    complete_electrical_system_or_visual_parity_claimed=False)
(ROOT/'validation/logic-gates-runtime-audit.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8')
print(json.dumps(report))
