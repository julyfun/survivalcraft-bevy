"""Audit this phase against its literal pre-phase evidence and real process reports."""
import gzip,hashlib,json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
def read(name):return json.loads((ROOT/name).read_bytes())
def sha(raw):return hashlib.sha256(raw).hexdigest()
baseline=read('target/delay-gates-frozen-after-commit.json');base=baseline['commit'];assert base.startswith('87a1a47')
for row in baseline['files']:assert sha((ROOT/row['file']).read_bytes())==row['raw_sha256'],row['file']
protected=Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json'
assert sha(protected.read_bytes())=='799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
raw=gzip.decompress((ROOT/'tests/fixtures/stateful-electric24/reference.json.gz').read_bytes());manifest=read('tests/fixtures/stateful-electric24/manifest.json');assert sha(raw)==manifest['sha256']
for name in ['stateful-electric-reference-final2','stateful-electric-reference-repeat2']:assert (ROOT/'target'/name/'reference.json').read_bytes()==raw
r=json.loads(raw);assert r['assemblies']['Survivalcraft.exe']=='74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
assert len(r['traces'])==240 and sum(len(t['frames']) for t in r['traces'])==30720
assert len(r['networks'])==24 and sum(len(t['frames']) for t in r['networks'])==4320
pack=read('src/data/stateful-electric-shapes24.json.manifest.json');packed=(ROOT/'src/data/stateful-electric-shapes24.json.gz').read_bytes()
assert sha(packed)==pack['gzip_sha256'] and sha(gzip.decompress(packed))==pack['packed_sha256'] and pack['source_sha256']==manifest['sha256'] and not pack['simulation_traces_embedded']
rea=read('validation/stateful-electric-rea-evidence.json');assert len(rea['methods'])==86 and not any(m['truncated'] for m in rea['methods'])
assert all(a['coverage']['state']=='complete' and not a['selection']['unmatched_type_names'] for a in rea['artifacts'])
assert read('validation/stateful-electric-source-rules.json')==dict(ports=18432,placements=300,rotations=52,differences=0)
assert read('validation/stateful-electric-source-state.json')==dict(courses=240,frames=30720,ordered_input_float_bits_and_reload_differences=0)
assert read('validation/stateful-electric-source-networks.json')==dict(networks=24,frames=4320,float_bits_topology_queues_terrain_and_persistence_differences=0)
assert read('validation/stateful-electric-source-persistence.json')==dict(queries=7,save_limit=501,signed_zero_preserved=True,invalid_inputs_rejected=6,differences=0)
assert read('validation/stateful-electric-source-geometry.json')==dict(blocks=2,variants=48,vertices=1152,rays=1152,differences=0)
cases=read('validation/stateful-electric-authority.json');interactions=read('validation/stateful-electric-authority-interactions.json');assert [len(cases),len(interactions)]==[4,8]
assert all(not r['post_runtime_state_injection'] for r in cases+interactions)
assert all(r['settled_evaluations']==0 and r['actual_runtime_restart'] and r['rotation_clears_memory'] for r in cases)
binary=ROOT/'target/dev/debug/survivalcraft-bevy-stateful-electric-preview-v1.exe';binary_sha=sha(binary.read_bytes())
old={'survivalcraft-bevy-electricity-preview.exe':'25744d7962c76312e7331ab5492d68c9f4ed04d798846e944dbea55cccdc2198','survivalcraft-bevy-logic-gates-preview.exe':'0a40dd10443e5d8edabb867906669a1b7c677f6320c29f9209089507fd1d6941','survivalcraft-bevy-ranged-preview-v3.exe':'2771a5b66490f260ac7bb4863fc88982da341bce2ea637e41a410f8595f27bb8','survivalcraft-bevy-voltage-editor-preview-v3.exe':'a9320eb56125d168acc521098ef30140bf604eda93108f1d271b152d9a310897','survivalcraft-bevy-delay-gates-preview-v1.exe':'006abd536cb01a8f6312ebc1ab0b79932cac59fb6d6ce3d2bb677c85952c8876'}
for name,digest in old.items():assert sha((binary.parent/name).read_bytes())==digest
cli=read('validation/stateful-electric-cli-rejections.json');assert cli['binary_sha256']==binary_sha and len(cli['cases'])==7 and all(r['rejected'] for r in cli['cases'])
images=[]
for mode in ['Survival','Creative']:
    server=read(f'validation/stateful-electric-server-{mode}.json');assert server['binary_sha256']==binary_sha and server['protocol']==38 and server['save_version']==8
    assert server['server_processes']==server['independent_tcp_clients']==2 and server['actual_restart_rebuilds_graph'] and server['signed_zero_original_reload_loses_overflow'] and not server['post_runtime_state_injection']
    for locale,dpi in [('en-US',1),('zh-CN',2)]:
        prefix=f'stateful-electric-native-{mode}-{locale}-dpi{dpi}'
        native=read(f'validation/{prefix}.json');check=read(f'validation/{prefix}-check.json');assert check['binary_sha256']==binary_sha and check['states']==17 and check['save_snapshot_barriers']==17
        assert not native['post_runtime_authority_or_camera_writes'] and not native['physical_input_claimed'] and not check['pixel_parity_claimed']
        assert check['counter_two_face_outputs'] and check['latch_clock_toggle'] and check['rotation_clears_both_memories'] and check['inventory_unchanged']
        assert len(native['states'])==17
        for row in native['states']:
            assert row['render']['ready'] and row['tick']>row['snapshot_after_save']
            path=ROOT/'validation'/row['image'];assert path.read_bytes().startswith(b'\x89PNG\r\n\x1a\n')
            images.append(dict(file=row['image'],sha256=sha(path.read_bytes())))
assert len(images)==68
assert '259 passed; 0 failed; 0 ignored' in (ROOT/'target/stateful-electric-final-tests.log').read_text(encoding='utf8')
clippy=(ROOT/'target/stateful-electric-clippy2.log').read_text(encoding='utf8');assert 'Finished' in clippy and 'error:' not in clippy
for name in ['src/stateful_electric.rs','src/electric_memory.rs']:
    production=(ROOT/name).read_text(encoding='utf8').split('#[cfg(test)]')[0]
    assert all(word not in production for word in ['WindowEvent','KeyCode','Fluent','AssetServer','serde_json','std::fs'])
report=dict(base=base,frozen_literal_files=len(baseline['files']),protected_save_unchanged=True,protocol=38,max_save_version=8,binary_sha256=binary_sha,source_state_frames=30720,source_network_frames=4320,source_save_limit=501,authority_cases=12,actual_runtime_restarts=4,native_states=68,independent_server_processes=4,tests=259,images=images,whole_game_or_electrical_system_complete=False)
(ROOT/'validation/stateful-electric-runtime-audit.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps({k:v for k,v in report.items() if k!='images'}))
