"""Audit complete delay mechanisms, authority and native evidence against literal frozen bytes."""
import gzip,hashlib,json,subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
def read(p):return json.loads((ROOT/p).read_bytes())
def sha(b):return hashlib.sha256(b).hexdigest()
def git(*args):return subprocess.check_output(['git',*args],cwd=ROOT)
baseline=read('target/voltage-editor-frozen-after-commit.json');base=baseline['commit'];assert base.startswith('a6e4e55')
for r in baseline['files']:assert sha((ROOT/r['file']).read_bytes())==r['raw_sha256'],r['file']
for p in ['Cargo.toml','Cargo.lock','.cargo/config.toml','rust-toolchain.toml','src/server.rs','src/save.rs']:
    assert git('diff',base,'--',p)==b'',p
protected=Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json'
assert sha(protected.read_bytes())=='799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
for family,dirs in [('delay-gates24',['delay-gates-reference-final','delay-gates-reference-repeat']),('delay-editor24',['delay-editor-reference-world1','delay-editor-reference-world-repeat'])]:
    raw=gzip.decompress((ROOT/'tests/fixtures'/family/'reference.json.gz').read_bytes());m=read(f'tests/fixtures/{family}/manifest.json');assert sha(raw)==m['sha256']
    source=json.loads(raw);assert source['assemblies']['Survivalcraft.exe']=='74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
    for d in dirs:assert (ROOT/'target'/d/'reference.json').read_bytes()==raw
pack=read('src/data/delay-gates-shapes24.json.manifest.json');packed=(ROOT/'src/data/delay-gates-shapes24.json.gz').read_bytes()
assert sha(packed)==pack['gzip_sha256'] and sha(gzip.decompress(packed))==pack['packed_sha256']
assert pack['source_sha256']==read('tests/fixtures/delay-gates24/manifest.json')['sha256'] and not pack['simulation_traces_embedded']
rea=read('validation/delay-gates-rea-evidence.json');assert len(rea['methods'])==107 and not any(m['truncated'] for m in rea['methods'])
assert all(a['coverage']['state']=='complete' and not a['selection']['unmatched_type_names'] for a in rea['artifacts'])
assert read('validation/delay-gates-source-rules.json')==dict(ports=18432,packing=63,placements=300,rotations=52,differences=0)
assert read('validation/delay-gates-source-history.json')==dict(courses=22,frames=14300,cache_queries=40,max_pending=300,float_bits_and_history_differences=0)
assert read('validation/delay-gates-source-networks.json')==dict(networks=14,frames=4680,float_bits_topology_queues_and_terrain_differences=0)
assert read('validation/delay-gates-source-geometry.json')['differences']==0
assert read('validation/delay-editor-source-rules.json')==dict(items=240,labels=256,button_queries=768,quantization=2816,differences=0)
assert read('validation/delay-editor-source-world.json')==dict(courses=24,frames=2400,float_bits_topology_queues_and_terrain_differences=0)
net=read('validation/delay-gates-authority-networks.json');edits=read('validation/delay-gates-authority-editing.json');interactions=read('validation/delay-gates-authority-interactions.json');rejected=read('validation/delay-gates-authority-rejections.json')
assert [len(net),len(edits),len(interactions),len(rejected)]==[28,4,8,16]
assert all(not r['post_runtime_state_injection'] for r in net+edits+interactions+rejected)
assert all(r['settled_evaluations']==0 and r['actual_runtime_restart'] and r['post_restart_edit_or_switch_rebuilds_graph'] for r in net)
binary=ROOT/'target/dev/debug/survivalcraft-bevy-delay-gates-preview-v1.exe';binary_sha=sha(binary.read_bytes())
assert sha((binary.parent/'survivalcraft-bevy-voltage-editor-preview-v3.exe').read_bytes())=='a9320eb56125d168acc521098ef30140bf604eda93108f1d271b152d9a310897'
cli=read('validation/delay-gates-cli-rejections.json');assert cli['binary_sha256']==binary_sha and len(cli['cases'])==5
assert all(r['rejected'] for r in cli['cases'])
images=[];open_states=0
for mode in ['Survival','Creative']:
    server=read(f'validation/delay-gates-server-{mode}.json');assert server['binary_sha256']==binary_sha and server['protocol']==38 and server['save_version']==7
    assert server['actual_restart_rebuilds_graph'] and server['post_restart_program_and_switch'] and server['zero_and_255_delay_shared_lamp']
    assert server['server_processes']==server['independent_tcp_clients']==2
    for locale,dpi in [('en-US',1),('zh-CN',2)]:
        prefix=f'delay-gates-native-{mode}-{locale}-dpi{dpi}'
        native=read(f'validation/{prefix}.json');check=read(f'validation/{prefix}-check.json');assert check['binary_sha256']==binary_sha
        assert len(native['states'])==35 and check['legacy_voltage_and_nested_inventory'] and check['delay_plus_minus_and_bounds']
        assert not native['post_runtime_authority_or_camera_writes'] and not native['physical_input_claimed']
        open_states+=len(check['pixel_checked_stages'])
        for r in native['states']:
            assert r['render']['ready'] and r['tick']>r['snapshot_after_save']
            p=ROOT/'validation'/r['image'];assert p.read_bytes().startswith(b'\x89PNG\r\n\x1a\n');images.append(dict(file=r['image'],sha256=sha(p.read_bytes())))
assert open_states==88
assert '248 passed; 0 failed; 0 ignored' in (ROOT/'target/delay-gates-final-tests.log').read_text(encoding='utf8')
clippy=(ROOT/'target/delay-gates-clippy.log').read_text(encoding='utf8');assert 'Finished' in clippy and 'error:' not in clippy
production=(ROOT/'src/delay_gates.rs').read_text(encoding='utf8').split('#[cfg(test)]')[0]
assert all(x not in production for x in ['WindowEvent','KeyCode','Fluent','AssetServer','serde_json','std::fs'])
report=dict(base=base,frozen_literal_files=len(baseline['files']),protected_save_unchanged=True,protocol=38,max_save_version=7,binary_sha256=binary_sha,source_history_frames=14300,source_network_frames=4680,source_edit_continuation_frames=2400,authority_cases=56,actual_runtime_restarts=28,native_states=140,native_pixel_stages=open_states,independent_server_processes=4,tests=248,images=images,whole_game_or_electrical_system_complete=False)
(ROOT/'validation/delay-gates-runtime-audit.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8')
print(json.dumps({k:v for k,v in report.items() if k!='images'}))
