"""Audit original dropped-food behavior, shared runtime, native flow and literal history."""
import ast,gzip,hashlib,json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
def read(name):return json.loads((ROOT/name).read_bytes())
def sha(raw):return hashlib.sha256(raw).hexdigest()
baseline=read('target/herding-frozen-after-commit.json');base=baseline['commit'];assert base.startswith('6d80baf')
for row in baseline['files']:assert sha((ROOT/row['file']).read_bytes())==row['raw_sha256'],row['file']
protected=Path.home()/'AppData/Local/julyfun/SurvivalcraftBevy/data/survival-continent-9217.server.json'
assert sha(protected.read_bytes())=='799517cd1d06eac7804deea841039e31eb1f06efbe2f59356c6735624c78c68b'
raw=gzip.decompress((ROOT/'tests/fixtures/eating24/reference.json.gz').read_bytes());manifest=read('tests/fixtures/eating24/manifest.json');assert sha(raw)==manifest['sha256']=='0e7d7d6a0b8edd0e001da60dd5680c913073cf31a878d0dab50efe05f0ec91f0'
for d in ['eating-reference-fixed-phase','eating-reference-fixed-phase-repeat']:assert (ROOT/'target'/d/'reference.json').read_bytes()==raw
source=json.loads(raw);assert source['assemblies']['Survivalcraft.exe']=='74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'
assert source['metadata']==read('src/data/animal-food24.json')
assert len(source['metadata']['profiles'])==73 and len(source['metadata']['food_types'])==1024
assert len(source['cache'])==12 and sum(len(t['events']) for t in source['cache'])==228 and len(source['selector'])==1080
assert len(source['traces'])==48 and sum(len(t['frames']) for t in source['traces'])==34560
assert len(source['coupled'])==6 and sum(len(t['frames']) for t in source['coupled'])==5400
for t in source['coupled']:assert t['frames'][-1]['count']==0 and t['frames'][-1]['removed'] and t['frames'][-1]['state']['satiation']>.7
behavior=read('src/data/behavior24.json')['profiles'];assert sum(behavior[k]['walk'] and behavior[k]['look'] for k in source['metadata']['profiles'])==50
rea=read('validation/eating-rea-evidence.json');assert len(rea['methods'])==151 and not any(m['truncated'] for m in rea['methods'])
assert all(a['coverage']['state']=='complete' and not a['selection']['unmatched_type_names'] for a in rea['artifacts'])
assert read('validation/eating-source-state.json')==dict(bit_differences=0,frames=34560,sounds=1078,traces=48)
consume=read('validation/eating-authority-consume.json');diet=read('validation/eating-authority-diet-reload.json');pickup=read('validation/eating-authority-pickup.json')
assert len(consume)==4 and len(diet)==6 and len(pickup)==2 and all(not r['post_runtime_state_injection'] for r in consume+diet+pickup)
assert all(r['actual_runtime_restart'] and r['random_preserved'] and r['transient_satiation_reset'] and r['second_meal'] and r['replicas_agree'] for r in consume)
assert sum(r['case']=='midmeal-actual-runtime-restart' for r in diet)==2
assert sum(r['case']=='horse-bread-consumed' for r in diet)==2 and sum(r['case']=='cow-bread-rejected' for r in diet)==2
assert all(r['ordinary_forward_walk'] and r['player_recovered_count']==3 and r['animal_satiation']==0 and r['removed_callback_cleared_target'] for r in pickup)
binary=ROOT/'target/dev/debug/survivalcraft-bevy-eating-preview-v1.exe';binary_sha=sha(binary.read_bytes())
# Read the prior immutable binary literals without executing the older audit.
old={}
for node in ast.parse((ROOT/'tools/check_herding_runtime.py').read_text(encoding='utf8')).body:
    if isinstance(node,ast.Assign):
        for target in node.targets:
            if isinstance(target,ast.Name) and target.id=='old':old.update(ast.literal_eval(node.value))
            elif isinstance(target,ast.Subscript) and isinstance(target.value,ast.Name) and target.value.id=='old':old[ast.literal_eval(target.slice)]=ast.literal_eval(node.value)
old['survivalcraft-bevy-herding-preview-v1.exe']='24772b3b81de4262843bbcab4f826b1572a5fa8582adbc1c24e4e9bfbf7743a4'
assert len(old)==9
for name,digest in old.items():assert sha((binary.parent/name).read_bytes())==digest
cli=read('validation/animal-eating-cli-rejections.json');assert cli['binary_sha256']==binary_sha and len(cli['cases'])==7 and all(r['rejected'] for r in cli['cases'])
images=[]
for mode in ['Survival','Creative']:
    server=read(f'validation/eating-server-{mode}.json');assert server['binary_sha256']==binary_sha and server['protocol']==38 and server['save_version']==7
    assert server['server_processes']==server['independent_tcp_clients']==2 and server['animal_consumed'] and server['actual_restart'] and server['replicas_agree'] and server['random_preserved'] and not server['post_runtime_state_injection']
    for locale,dpi in [('en-US',1),('zh-CN',2)]:
        prefix=f'eating-native-{mode}-{locale}-dpi{dpi}';native=read(f'validation/{prefix}.json');check=read(f'validation/{prefix}-check.json')
        assert check['binary_sha256']==binary_sha and check['states']==3 and check['save_snapshot_barriers']==3
        assert not native['post_runtime_authority_or_camera_writes'] and not native['physical_input_claimed'] and not check['pixel_parity_claimed']
        assert check['ordinary_q_drop'] and check['animal_consumption'] and check['renderer_ran']
        for row in native['states']:
            assert row['render']['ready'] and row['tick']>row['snapshot_after_save'];p=ROOT/'validation'/row['image'];assert p.read_bytes().startswith(b'\x89PNG\r\n\x1a\n');images.append(dict(file=row['image'],sha256=sha(p.read_bytes())))
assert len(images)==12
assert '289 passed; 0 failed; 0 ignored' in (ROOT/'target/eating-final-tests.log').read_text(encoding='utf8')
clippy=(ROOT/'target/eating-clippy.log').read_text(encoding='utf8');assert 'Finished' in clippy and 'error:' not in clippy
production=(ROOT/'src/animal_eating.rs').read_text(encoding='utf8').split('#[cfg(test)]\n#[path')[0]
assert all(w not in production for w in ['WindowEvent','KeyCode','Fluent','AssetServer','std::fs','Core','Runtime','tests/fixtures'])
report=dict(base=base,frozen_literal_files=len(baseline['files']),protected_save_unchanged=True,protocol=38,max_save_version=9,course_save_version=7,binary_sha256=binary_sha,source_frames=34560,source_cache_events=228,source_selector_cases=1080,source_sound_outputs=1078,separate_original_coupled_frames=5400,ground_templates_integrated=50,rea_methods=151,authority_cases=12,actual_runtime_restarts=6,native_states=12,independent_server_processes=4,tests=289,images=images,whole_game_or_animal_system_complete=False)
(ROOT/'validation/eating-runtime-audit.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf8');print(json.dumps({k:v for k,v in report.items() if k!='images'}))
