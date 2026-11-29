"""Cross-check original execution, shared authority, native replay and frozen evidence."""
import gzip,hashlib,json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
def read(name):return json.loads((ROOT/name).read_bytes())
def sha(raw):return hashlib.sha256(raw).hexdigest()
baseline=read('target/stateful-electric-frozen-after-commit.json');base=baseline['commit'];assert base.startswith('ebc7a1e')
for row in baseline['files']:assert sha((ROOT/row['file']).read_bytes())==row['raw_sha256'],row['file']
protected=Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json'
assert sha(protected.read_bytes())=='799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
raw=gzip.decompress((ROOT/'tests/fixtures/converters24/reference.json.gz').read_bytes());m=read('tests/fixtures/converters24/manifest.json');assert sha(raw)==m['sha256']
for d in ['converters-reference-final','converters-reference-final-repeat']:assert (ROOT/'target'/d/'reference.json').read_bytes()==raw
source=json.loads(raw);assert source['assemblies']['Survivalcraft.exe']=='74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
assert len(source['traces'])==96 and sum(len(t['frames']) for t in source['traces'])==12288
assert len(source['networks'])==40 and sum(len(t['frames']) for t in source['networks'])==7200
pack=read('src/data/converters-shapes24.json.manifest.json');packed=(ROOT/'src/data/converters-shapes24.json.gz').read_bytes()
assert sha(packed)==pack['gzip_sha256'] and sha(gzip.decompress(packed))==pack['packed_sha256'] and pack['source_sha256']==m['sha256'] and not pack['simulation_traces_embedded']
rea=read('validation/converters-rea-evidence.json');assert len(rea['methods'])==83 and not any(m['truncated'] for m in rea['methods'])
assert all(a['coverage']['state']=='complete' and not a['selection']['unmatched_type_names'] for a in rea['artifacts'])
assert read('validation/converters-source-rules.json')==dict(ports=64512,wire_faces=7680,wire_textures=7680,packing=63,wire_placements=1350,placements=300,rotations=52,differences=0)
assert read('validation/converters-source-state.json')==dict(courses=96,frames=12288,duplicate_sum_above_one=True,disconnected_adc_holds_bits=True,ordered_float_bits_differences=0)
assert read('validation/converters-source-networks.json')==dict(networks=40,frames=7200,three_through_axes=True,five_materials=True,float_bits_topology_queue_and_terrain_differences=0)
assert read('validation/converters-source-geometry.json')==dict(blocks=2,variants=48,vertices=1152,rays=1152,differences=0)
net=read('validation/converters-authority-networks.json');interact=read('validation/converters-authority-interactions.json');place=read('validation/converters-authority-through-placement.json');through=read('validation/converters-authority-through-signals.json')
assert [len(net),len(interact),len(place),len(through)]==[20,8,15,15]
assert all(not r['post_runtime_state_injection'] for r in net+interact+place+through)
assert all(r['source_gray_combinations']==16 and r['settled_evaluations']==0 and r['actual_runtime_restart'] and r['save_version']==7 for r in net)
assert all(r['actual_runtime_restart'] and r['normal_cube_mining_drops_both_supported_devices'] for r in through)
binary=ROOT/'target/dev/debug/survivalcraft-bevy-converters-preview-v1.exe';binary_sha=sha(binary.read_bytes())
old={'survivalcraft-bevy-electricity-preview.exe':'25744d7962c76312e7331ab5492d68c9f4ed04d798846e944dbea55cccdc2198','survivalcraft-bevy-logic-gates-preview.exe':'0a40dd10443e5d8edabb867906669a1b7c677f6320c29f9209089507fd1d6941','survivalcraft-bevy-ranged-preview-v3.exe':'2771a5b66490f260ac7bb4863fc88982da341bce2ea637e41a410f8595f27bb8','survivalcraft-bevy-voltage-editor-preview-v3.exe':'a9320eb56125d168acc521098ef30140bf604eda93108f1d271b152d9a310897','survivalcraft-bevy-delay-gates-preview-v1.exe':'006abd536cb01a8f6312ebc1ab0b79932cac59fb6d6ce3d2bb677c85952c8876','survivalcraft-bevy-stateful-electric-preview-v1.exe':'c31655eeded154fe74a40bbf830b85e4dfbfc9c9b327c4de45a6593f42edd9c0'}
for name,digest in old.items():assert sha((binary.parent/name).read_bytes())==digest
cli=read('validation/converters-cli-rejections.json');assert cli['binary_sha256']==binary_sha and len(cli['cases'])==7 and all(r['rejected'] for r in cli['cases'])
images=[]
for mode in ['Survival','Creative']:
    server=read(f'validation/converters-server-{mode}.json');assert server['binary_sha256']==binary_sha and server['protocol']==38 and server['save_version']==7
    assert server['server_processes']==server['independent_tcp_clients']==2 and server['actual_restart_rebuilds_graph'] and server['source_gray_combinations']==16 and not server['post_runtime_state_injection']
    for locale,dpi in [('en-US',1),('zh-CN',2)]:
        prefix=f'converters-native-{mode}-{locale}-dpi{dpi}';native=read(f'validation/{prefix}.json');check=read(f'validation/{prefix}-check.json')
        assert check['binary_sha256']==binary_sha and check['states']==23 and check['save_snapshot_barriers']==23
        assert not native['post_runtime_authority_or_camera_writes'] and not native['physical_input_claimed'] and not check['pixel_parity_claimed']
        assert check['source_gray_combinations']==16 and check['four_separate_outputs'] and check['normal_walk_around_wall'] and check['normal_adc_rotation'] and check['inventory_unchanged']
        for row in native['states']:
            assert row['render']['ready'] and row['tick']>row['snapshot_after_save'];p=ROOT/'validation'/row['image'];assert p.read_bytes().startswith(b'\x89PNG\r\n\x1a\n');images.append(dict(file=row['image'],sha256=sha(p.read_bytes())))
assert len(images)==92
assert '267 passed; 0 failed; 0 ignored' in (ROOT/'target/converters-final-tests.log').read_text(encoding='utf8')
clippy=(ROOT/'target/converters-clippy2.log').read_text(encoding='utf8');assert 'Finished' in clippy and 'error:' not in clippy
for name in ['src/signal_converter.rs','src/wire_through.rs']:
    production=(ROOT/name).read_text(encoding='utf8').split('#[cfg(test)]')[0];assert all(w not in production for w in ['WindowEvent','KeyCode','Fluent','AssetServer','serde_json','std::fs'])
report=dict(base=base,frozen_literal_files=len(baseline['files']),protected_save_unchanged=True,protocol=38,max_save_version=8,binary_sha256=binary_sha,source_state_frames=12288,source_network_frames=7200,through_materials=5,through_axes=3,authority_cases=58,actual_runtime_restarts=35,native_states=92,independent_server_processes=4,tests=267,images=images,whole_game_or_electrical_system_complete=False)
(ROOT/'validation/converters-runtime-audit.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps({k:v for k,v in report.items() if k!='images'}))
